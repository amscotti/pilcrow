//! Modal overlays for the window shell: the Command Palette and the local
//! Browse Versions history browser.

use std::any::TypeId;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::prelude::*;
use gpui::{
    Action, AnyElement, App, Context, FocusHandle, FontWeight, KeyBinding, KeyDownEvent, Menu,
    MenuItem, MouseDownEvent, Role, SharedString, Window, div, px,
};
use pilcrow_commands::app_actions::ToggleCommandPalette;
use pilcrow_commands::menus;

use crate::{NoteWindow, app_data_root, backups, file, menu_options_for};

pub(crate) struct PaletteItem {
    pub(crate) category: String,
    pub(crate) label: String,
    pub(crate) shortcut: String,
    pub(crate) checked: bool,
    pub(crate) action: Box<dyn Action>,
}

pub(crate) struct CommandPaletteState {
    pub(crate) query: String,
    pub(crate) selected: usize,
    pub(crate) focus_handle: FocusHandle,
    pub(crate) items: Vec<PaletteItem>,
}

impl CommandPaletteState {
    pub(crate) fn filtered_indices(&self) -> Vec<usize> {
        let tokens: Vec<String> = self
            .query
            .split_whitespace()
            .map(|t| t.to_ascii_lowercase())
            .collect();
        self.items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                if tokens.is_empty() {
                    return true;
                }
                let haystack = format!("{} {}", item.category, item.label).to_ascii_lowercase();
                tokens.iter().all(|tok| haystack.contains(tok))
            })
            .map(|(index, _)| index)
            .collect()
    }
}

/// Maximum line rows rendered inside the Browse Versions pane so opening or
/// selecting a multi-thousand-line snapshot never shapes the whole document on
/// the UI thread in one frame.
const MAX_DISPLAY_LINES: usize = 200;

/// Maximum UTF-8 characters rendered per line row inside Browse Versions.
const MAX_LINE_CHARS: usize = 240;

/// Context lines retained around each changed hunk in the line-level diff.
const DIFF_CONTEXT_LINES: usize = 3;

/// Max DP matrix cells for exact LCS before falling back to a linear replace
/// hunk so huge rewrites stay fast and memory-bounded.
const MAX_DIFF_CELLS: usize = 250_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VersionViewMode {
    Diff,
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DiffKind {
    Context,
    Added,
    Removed,
    Separator,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DiffRow {
    pub(crate) kind: DiffKind,
    pub(crate) text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VersionDiff {
    pub(crate) rows: Vec<DiffRow>,
    pub(crate) added: usize,
    pub(crate) removed: usize,
    pub(crate) total_rows: usize,
    pub(crate) truncated: bool,
}

pub(crate) struct VersionEntry {
    pub(crate) path: PathBuf,
    pub(crate) label: String,
    pub(crate) summary: String,
}

pub(crate) struct LoadedVersion {
    pub(crate) index: usize,
    pub(crate) text: Arc<str>,
    pub(crate) words: usize,
    pub(crate) diff: VersionDiff,
    pub(crate) preview_lines: Vec<String>,
    pub(crate) total_preview_lines: usize,
    pub(crate) preview_truncated: bool,
}

pub(crate) struct VersionsModalState {
    pub(crate) generation: u64,
    pub(crate) selection_generation: u64,
    pub(crate) note_title: String,
    pub(crate) current_text: Arc<str>,
    pub(crate) has_path: bool,
    pub(crate) loading: bool,
    pub(crate) entries: Vec<VersionEntry>,
    pub(crate) selected: usize,
    pub(crate) view_mode: VersionViewMode,
    pub(crate) loading_selected: bool,
    pub(crate) loaded: Option<LoadedVersion>,
    pub(crate) selected_error: Option<String>,
    pub(crate) focus_handle: FocusHandle,
}

fn format_shortcut(bindings: &[KeyBinding]) -> String {
    let Some(binding) = bindings.last() else {
        return String::new();
    };
    let mut out = String::new();
    for (index, ks) in binding.keystrokes().iter().enumerate() {
        if index > 0 {
            out.push(' ');
        }
        let mods = ks.modifiers();
        if mods.control {
            out.push_str(if cfg!(target_os = "macos") {
                "⌃"
            } else {
                "Ctrl+"
            });
        }
        if mods.alt {
            out.push_str(if cfg!(target_os = "macos") {
                "⌥"
            } else {
                "Alt+"
            });
        }
        if mods.shift {
            out.push_str(if cfg!(target_os = "macos") {
                "⇧"
            } else {
                "Shift+"
            });
        }
        if mods.platform {
            out.push_str(if cfg!(target_os = "macos") {
                "⌘"
            } else {
                "Super+"
            });
        }
        let key: &str = ks.key();
        match key {
            "up" => out.push('↑'),
            "down" => out.push('↓'),
            "left" => out.push('←'),
            "right" => out.push('→'),
            "enter" => out.push('↵'),
            "backspace" => out.push('⌫'),
            "escape" => out.push_str("Esc"),
            _ => out.push_str(&key.to_ascii_uppercase()),
        }
    }
    out
}

fn collect_menu_items(menu: &Menu, prefix: &str, window: &Window, out: &mut Vec<PaletteItem>) {
    let category = if prefix.is_empty() {
        menu.name.to_string()
    } else {
        format!("{prefix} › {}", menu.name)
    };
    for item in &menu.items {
        match item {
            MenuItem::Action {
                name,
                action,
                checked,
                disabled,
                ..
            } => {
                if *disabled || action.as_any().type_id() == TypeId::of::<ToggleCommandPalette>() {
                    continue;
                }
                let shortcut = format_shortcut(&window.bindings_for_action(action.as_ref()));
                out.push(PaletteItem {
                    category: category.clone(),
                    label: name.to_string(),
                    shortcut,
                    checked: *checked,
                    action: action.boxed_clone(),
                });
            }
            MenuItem::Submenu(submenu) if !submenu.disabled => {
                collect_menu_items(submenu, &category, window, out);
            }
            _ => {}
        }
    }
}

pub(crate) fn build_palette_items(window: &Window, cx: &App) -> Vec<PaletteItem> {
    let menus = cx
        .get_menus()
        .unwrap_or_else(|| menus::menus(&menu_options_for(cx)).to_vec());
    let mut items = Vec::new();
    for menu in &menus {
        if !menu.disabled {
            collect_menu_items(menu, "", window, &mut items);
        }
    }
    items
}

pub(crate) fn format_version_stamp(stamp_ms: u64, now_ms: u64) -> String {
    let elapsed_secs = now_ms.saturating_sub(stamp_ms) / 1000;
    if elapsed_secs < 60 {
        "Just now".to_owned()
    } else if elapsed_secs < 3600 {
        let mins = elapsed_secs / 60;
        if mins == 1 {
            "1 minute ago".to_owned()
        } else {
            format!("{mins} minutes ago")
        }
    } else if elapsed_secs < 86_400 {
        let hrs = elapsed_secs / 3600;
        if hrs == 1 {
            "1 hour ago".to_owned()
        } else {
            format!("{hrs} hours ago")
        }
    } else {
        let days = elapsed_secs / 86_400;
        if days == 1 {
            "1 day ago".to_owned()
        } else {
            format!("{days} days ago")
        }
    }
}

fn format_byte_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} bytes")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn truncate_display_line(line: &str) -> String {
    let mut chars = line.chars();
    let mut out = String::new();
    for _ in 0..MAX_LINE_CHARS {
        let Some(ch) = chars.next() else {
            return out;
        };
        out.push(ch);
    }
    if chars.next().is_some() {
        out.push('…');
    }
    out
}

fn split_diff_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        Vec::new()
    } else {
        text.split('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line))
            .collect()
    }
}

/// Lightweight line-level diff comparing `snapshot` (old) to `current` (new),
/// with exact LCS for normal edits and an O(N) fallback for huge rewrites.
pub(crate) fn compute_line_diff(snapshot: &str, current: &str) -> VersionDiff {
    let old_lines = split_diff_lines(snapshot);
    let new_lines = split_diff_lines(current);

    let mut prefix = 0;
    while prefix < old_lines.len()
        && prefix < new_lines.len()
        && old_lines[prefix] == new_lines[prefix]
    {
        prefix += 1;
    }

    let mut old_end = old_lines.len();
    let mut new_end = new_lines.len();
    while old_end > prefix && new_end > prefix && old_lines[old_end - 1] == new_lines[new_end - 1] {
        old_end -= 1;
        new_end -= 1;
    }

    let mut ops: Vec<(DiffKind, &str)> = Vec::with_capacity(old_lines.len().max(new_lines.len()));
    for &line in &old_lines[..prefix] {
        ops.push((DiffKind::Context, line));
    }

    let old_mid = &old_lines[prefix..old_end];
    let new_mid = &new_lines[prefix..new_end];
    let mut added = 0usize;
    let mut removed = 0usize;

    let m = old_mid.len();
    let n = new_mid.len();
    if m == 0 {
        for &line in new_mid {
            ops.push((DiffKind::Added, line));
            added += 1;
        }
    } else if n == 0 {
        for &line in old_mid {
            ops.push((DiffKind::Removed, line));
            removed += 1;
        }
    } else if m.saturating_mul(n) <= MAX_DIFF_CELLS {
        let cols = n + 1;
        let mut dp = vec![0u32; (m + 1) * cols];
        for i in (0..m).rev() {
            for j in (0..n).rev() {
                dp[i * cols + j] = if old_mid[i] == new_mid[j] {
                    dp[(i + 1) * cols + (j + 1)] + 1
                } else {
                    dp[(i + 1) * cols + j].max(dp[i * cols + (j + 1)])
                };
            }
        }
        let mut i = 0;
        let mut j = 0;
        while i < m && j < n {
            if old_mid[i] == new_mid[j] {
                ops.push((DiffKind::Context, old_mid[i]));
                i += 1;
                j += 1;
            } else if dp[(i + 1) * cols + j] >= dp[i * cols + (j + 1)] {
                ops.push((DiffKind::Removed, old_mid[i]));
                removed += 1;
                i += 1;
            } else {
                ops.push((DiffKind::Added, new_mid[j]));
                added += 1;
                j += 1;
            }
        }
        while i < m {
            ops.push((DiffKind::Removed, old_mid[i]));
            removed += 1;
            i += 1;
        }
        while j < n {
            ops.push((DiffKind::Added, new_mid[j]));
            added += 1;
            j += 1;
        }
    } else {
        for &line in old_mid {
            ops.push((DiffKind::Removed, line));
            removed += 1;
        }
        for &line in new_mid {
            ops.push((DiffKind::Added, line));
            added += 1;
        }
    }

    for &line in &old_lines[old_end..] {
        ops.push((DiffKind::Context, line));
    }

    if added == 0 && removed == 0 {
        return VersionDiff {
            rows: Vec::new(),
            added: 0,
            removed: 0,
            total_rows: 0,
            truncated: false,
        };
    }

    let mut keep = vec![false; ops.len()];
    for (idx, &(kind, _)) in ops.iter().enumerate() {
        if kind != DiffKind::Context {
            let start = idx.saturating_sub(DIFF_CONTEXT_LINES);
            let end = (idx + DIFF_CONTEXT_LINES + 1).min(ops.len());
            for slot in &mut keep[start..end] {
                *slot = true;
            }
        }
    }

    let mut all_rows: Vec<DiffRow> = Vec::new();
    let mut skipped = 0usize;
    for (idx, &(kind, line)) in ops.iter().enumerate() {
        if keep[idx] {
            if skipped > 0 {
                let noun = if skipped == 1 { "line" } else { "lines" };
                all_rows.push(DiffRow {
                    kind: DiffKind::Separator,
                    text: format!("… {skipped} unchanged {noun} …"),
                });
                skipped = 0;
            }
            all_rows.push(DiffRow {
                kind,
                text: truncate_display_line(line),
            });
        } else {
            skipped += 1;
        }
    }
    if skipped > 0 {
        let noun = if skipped == 1 { "line" } else { "lines" };
        all_rows.push(DiffRow {
            kind: DiffKind::Separator,
            text: format!("… {skipped} unchanged {noun} …"),
        });
    }

    let total_rows = all_rows.len();
    let truncated = total_rows > MAX_DISPLAY_LINES;
    if truncated {
        all_rows.truncate(MAX_DISPLAY_LINES);
    }

    VersionDiff {
        rows: all_rows,
        added,
        removed,
        total_rows,
        truncated,
    }
}

/// Load list metadata cheaply (timestamp + file size) without reading snapshot
/// bodies into memory.
pub(crate) fn load_version_entries(root: &Path, path: &Path) -> Vec<VersionEntry> {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    backups::versions(root, path)
        .into_iter()
        .take(50)
        .map(|vpath| {
            let stamp_ms = vpath
                .file_stem()
                .and_then(|s| s.to_str())
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let label = format_version_stamp(stamp_ms, now_ms);
            let summary = match std::fs::metadata(&vpath) {
                Ok(meta) => format_byte_size(meta.len()),
                Err(_) => "Unreadable".to_owned(),
            };
            VersionEntry {
                path: vpath,
                label,
                summary,
            }
        })
        .collect()
}

/// Read one selected snapshot on demand (off the UI thread), compute its word
/// count, bounded full preview lines, and line-level diff against `current`.
pub(crate) fn load_version_detail(
    index: usize,
    vpath: &Path,
    current: &str,
) -> Result<LoadedVersion, String> {
    let bytes =
        file::read_bounded(vpath, file::MAX_NOTE_BYTES).map_err(|err| format!("{err:#}"))?;
    let text = String::from_utf8(bytes).map_err(|_| "Snapshot is not valid UTF-8.".to_owned())?;
    let mut blocks = Vec::new();
    pilcrow_core::scan_blocks(&text, &mut blocks);
    let words = pilcrow_core::stats::count_words(&text, &blocks);
    let diff = compute_line_diff(&text, current);
    let mut preview_lines = Vec::new();
    let mut total_preview_lines = 0usize;
    for line in text.lines() {
        if preview_lines.len() < MAX_DISPLAY_LINES {
            preview_lines.push(truncate_display_line(line));
        }
        total_preview_lines += 1;
    }
    let preview_truncated = total_preview_lines > MAX_DISPLAY_LINES;
    Ok(LoadedVersion {
        index,
        text: Arc::from(text),
        words,
        diff,
        preview_lines,
        total_preview_lines,
        preview_truncated,
    })
}

impl NoteWindow {
    pub(crate) fn toggle_command_palette(
        &mut self,
        _: &pilcrow_commands::app_actions::ToggleCommandPalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.palette.take().is_some() {
            self.focus_editor(window, cx);
            cx.notify();
            return;
        }
        self.versions_modal = None;
        let focus_handle = cx.focus_handle();
        let items = build_palette_items(window, cx);
        window.focus(&focus_handle, cx);
        self.palette = Some(CommandPaletteState {
            query: String::new(),
            selected: 0,
            focus_handle,
            items,
        });
        cx.notify();
    }

    pub(crate) fn execute_palette_action(
        &mut self,
        filtered_pos: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let action = {
            let Some(palette) = self.palette.as_ref() else {
                return;
            };
            let filtered = palette.filtered_indices();
            filtered
                .get(filtered_pos)
                .and_then(|&idx| palette.items.get(idx))
                .map(|item| item.action.boxed_clone())
        };
        self.palette = None;
        self.focus_editor(window, cx);
        if let Some(action) = action {
            window.dispatch_action(action, cx);
        }
        cx.notify();
    }

    pub(crate) fn on_palette_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        if key == "escape" {
            cx.stop_propagation();
            self.palette = None;
            self.focus_editor(window, cx);
            cx.notify();
            return;
        }
        if key == "enter" {
            cx.stop_propagation();
            let selected = self.palette.as_ref().map_or(0, |p| p.selected);
            self.execute_palette_action(selected, window, cx);
            return;
        }
        let Some(palette) = self.palette.as_mut() else {
            return;
        };
        let filtered_len = palette.filtered_indices().len();
        let ctrl_only = mods.control && !mods.shift && !mods.alt && !mods.platform;
        if key == "down" || (ctrl_only && key == "n") {
            cx.stop_propagation();
            if filtered_len > 0 {
                palette.selected = (palette.selected + 1).min(filtered_len - 1);
                cx.notify();
            }
            return;
        }
        if key == "up" || (ctrl_only && key == "p") {
            cx.stop_propagation();
            palette.selected = palette.selected.saturating_sub(1);
            cx.notify();
            return;
        }
        if key == "backspace" {
            cx.stop_propagation();
            palette.query.pop();
            palette.selected = 0;
            cx.notify();
            return;
        }
        if !mods.control
            && !mods.platform
            && !mods.alt
            && let Some(ch) = &event.keystroke.key_char
        {
            cx.stop_propagation();
            palette.query.push_str(ch);
            palette.selected = 0;
            cx.notify();
        }
    }

    pub(crate) fn browse_versions(
        &mut self,
        _: &pilcrow_commands::app_actions::BrowseVersions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.versions_generation = self.versions_generation.wrapping_add(1);
        let generation = self.versions_generation;
        if self.versions_modal.take().is_some() {
            self.focus_editor(window, cx);
            cx.notify();
            return;
        }
        self.palette = None;
        let focus_handle = cx.focus_handle();
        let note_title = self.title(cx);
        let Some(path) = self.path.clone() else {
            window.focus(&focus_handle, cx);
            self.versions_modal = Some(VersionsModalState {
                generation,
                selection_generation: 0,
                note_title,
                current_text: Arc::from(""),
                has_path: false,
                loading: false,
                entries: Vec::new(),
                selected: 0,
                view_mode: VersionViewMode::Diff,
                loading_selected: false,
                loaded: None,
                selected_error: None,
                focus_handle,
            });
            cx.notify();
            return;
        };
        let root = app_data_root(cx);
        let current_text: Arc<str> = Arc::from(self.editor.read(cx).text());
        window.focus(&focus_handle, cx);
        self.versions_modal = Some(VersionsModalState {
            generation,
            selection_generation: 0,
            note_title,
            current_text,
            has_path: true,
            loading: true,
            entries: Vec::new(),
            selected: 0,
            view_mode: VersionViewMode::Diff,
            loading_selected: false,
            loaded: None,
            selected_error: None,
            focus_handle,
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let entries = cx
                .background_executor()
                .spawn(async move { load_version_entries(&root, &path) })
                .await;
            let _ = this.update(cx, |note, cx| {
                let should_load_first = if let Some(modal) = note.versions_modal.as_mut()
                    && modal.generation == generation
                {
                    modal.entries = entries;
                    modal.loading = false;
                    modal.selected = 0;
                    !modal.entries.is_empty()
                } else {
                    false
                };
                if should_load_first {
                    note.select_version(0, cx);
                } else {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn select_version(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(modal) = self.versions_modal.as_mut() else {
            return;
        };
        if index >= modal.entries.len() {
            return;
        }
        if modal
            .loaded
            .as_ref()
            .is_some_and(|loaded| loaded.index == index)
            && !modal.loading_selected
            && modal.selected == index
        {
            return;
        }
        modal.selected = index;
        modal.selection_generation = modal.selection_generation.wrapping_add(1);
        let generation = modal.generation;
        let selection_generation = modal.selection_generation;
        let vpath = modal.entries[index].path.clone();
        modal.loading_selected = true;
        modal.loaded = None;
        modal.selected_error = None;
        let current_text = Arc::clone(&modal.current_text);
        cx.notify();

        cx.spawn(async move |this, cx| {
            let detail = cx
                .background_executor()
                .spawn(async move { load_version_detail(index, &vpath, &current_text) })
                .await;
            let _ = this.update(cx, |note, cx| {
                if let Some(modal) = note.versions_modal.as_mut()
                    && modal.generation == generation
                    && modal.selection_generation == selection_generation
                {
                    modal.loading_selected = false;
                    match detail {
                        Ok(loaded) => {
                            modal.loaded = Some(loaded);
                            modal.selected_error = None;
                        }
                        Err(err) => {
                            modal.loaded = None;
                            modal.selected_error = Some(err);
                        }
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn restore_selected_version(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.versions_modal.as_ref().and_then(|modal| {
            modal
                .loaded
                .as_ref()
                .filter(|loaded| loaded.index == modal.selected)
                .map(|loaded| Arc::clone(&loaded.text))
        }) else {
            return;
        };
        self.versions_modal = None;
        self.focus_editor(window, cx);
        self.editor.update(cx, |editor, cx| {
            editor.replace_document_undoable(&text, window, cx);
        });
        cx.notify();
    }

    pub(crate) fn on_versions_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        if key == "escape" {
            cx.stop_propagation();
            self.versions_modal = None;
            self.focus_editor(window, cx);
            cx.notify();
            return;
        }
        if key == "enter" {
            cx.stop_propagation();
            self.restore_selected_version(window, cx);
            return;
        }
        let next = {
            let Some(modal) = self.versions_modal.as_ref() else {
                return;
            };
            if key == "down" {
                cx.stop_propagation();
                (!modal.entries.is_empty())
                    .then(|| (modal.selected + 1).min(modal.entries.len() - 1))
            } else if key == "up" {
                cx.stop_propagation();
                Some(modal.selected.saturating_sub(1))
            } else {
                None
            }
        };
        if let Some(index) = next {
            self.select_version(index, cx);
        }
    }

    pub(crate) fn render_palette_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let palette = self.palette.as_ref()?;
        let filtered = palette.filtered_indices();
        let selected = palette.selected.min(filtered.len().saturating_sub(1));
        let query_display = if palette.query.is_empty() {
            div()
                .text_color(self.tokens.dim)
                .child("Type a command…")
                .into_any_element()
        } else {
            div()
                .text_color(self.tokens.ink)
                .child(SharedString::from(palette.query.clone()))
                .into_any_element()
        };

        let mut list = div()
            .id("command-palette-list")
            .flex()
            .flex_col()
            .max_h(px(320.0))
            .overflow_y_scroll();
        if filtered.is_empty() {
            list = list.child(
                div()
                    .px(px(14.0))
                    .py(px(12.0))
                    .text_color(self.tokens.dim)
                    .child("No matching commands"),
            );
        } else {
            for (pos, &item_index) in filtered.iter().enumerate() {
                let item = &palette.items[item_index];
                let is_selected = pos == selected;
                let prefix = if item.checked { "✓ " } else { "" };
                let label = format!("{prefix}{}", item.label);
                let mut row = div()
                    .id(SharedString::from(format!("palette-item-{pos}")))
                    .debug_selector(move || format!("palette-item-{pos}"))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .px(px(14.0))
                    .py(px(7.0))
                    .cursor_pointer()
                    .when(is_selected, |row| row.bg(self.tokens.selection))
                    .on_click(cx.listener(move |note, _, window, cx| {
                        note.execute_palette_action(pos, window, cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .min_w(px(0.0))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_color(self.tokens.dim)
                                    .child(SharedString::from(item.category.clone())),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_color(self.tokens.ink)
                                    .font_weight(if is_selected {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .child(SharedString::from(label)),
                            ),
                    );
                if !item.shortcut.is_empty() {
                    row = row.child(
                        div()
                            .flex_shrink_0()
                            .text_color(self.tokens.mid)
                            .child(SharedString::from(item.shortcut.clone())),
                    );
                }
                list = list.child(row);
            }
        }

        Some(
            div()
                .id("command-palette-backdrop")
                .debug_selector(|| "command-palette-backdrop".into())
                .occlude()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .pt(px(56.0))
                .px(px(20.0))
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(|note, _: &MouseDownEvent, window, cx| {
                        note.palette = None;
                        note.focus_editor(window, cx);
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .id("command-palette")
                        .key_context("CommandPalette")
                        .debug_selector(|| "command-palette".into())
                        .role(Role::List)
                        .occlude()
                        .track_focus(&palette.focus_handle)
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .capture_key_down(cx.listener(Self::on_palette_key_down))
                        .w_full()
                        .max_w(px(520.0))
                        .rounded(px(8.0))
                        .bg(self.tokens.paper)
                        .border_1()
                        .border_color(self.tokens.rule)
                        .font_family("IBM Plex Mono")
                        .text_size(px(12.0))
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .child(
                            div()
                                .debug_selector(|| "command-palette-query".into())
                                .px(px(14.0))
                                .py(px(10.0))
                                .border_b_1()
                                .border_color(self.tokens.rule)
                                .bg(self.tokens.code_bg)
                                .child(query_display),
                        )
                        .child(list),
                )
                .into_any_element(),
        )
    }

    pub(crate) fn render_versions_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let modal = self.versions_modal.as_ref()?;
        let body = if !modal.has_path {
            div()
                .p(px(20.0))
                .text_color(self.tokens.mid)
                .child("Save this note first to start keeping local versions.")
                .into_any_element()
        } else if modal.loading {
            div()
                .p(px(20.0))
                .text_color(self.tokens.dim)
                .child("Loading saved versions…")
                .into_any_element()
        } else if modal.entries.is_empty() {
            div()
                .p(px(20.0))
                .text_color(self.tokens.mid)
                .child("No prior snapshots recorded for this note yet.")
                .into_any_element()
        } else {
            let selected = modal.selected.min(modal.entries.len() - 1);
            let mut sidebar = div()
                .id("versions-list")
                .w(px(220.0))
                .flex_shrink_0()
                .border_r_1()
                .border_color(self.tokens.rule)
                .flex()
                .flex_col()
                .overflow_y_scroll();
            for (pos, entry) in modal.entries.iter().enumerate() {
                let is_selected = pos == selected;
                sidebar = sidebar.child(
                    div()
                        .id(SharedString::from(format!("version-entry-{pos}")))
                        .debug_selector(move || format!("version-entry-{pos}"))
                        .px(px(12.0))
                        .py(px(8.0))
                        .cursor_pointer()
                        .when(is_selected, |row| row.bg(self.tokens.selection))
                        .on_click(cx.listener(move |note, _, _window, cx| {
                            note.select_version(pos, cx);
                        }))
                        .child(
                            div()
                                .text_color(self.tokens.ink)
                                .font_weight(if is_selected {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .child(SharedString::from(entry.label.clone())),
                        )
                        .child(
                            div()
                                .text_color(self.tokens.dim)
                                .text_size(px(11.0))
                                .child(SharedString::from(entry.summary.clone())),
                        ),
                );
            }
            let preview_pane = if modal.loading_selected {
                div()
                    .id("versions-preview")
                    .debug_selector(|| "versions-preview".into())
                    .flex_1()
                    .p(px(16.0))
                    .text_color(self.tokens.dim)
                    .child("Loading snapshot…")
                    .into_any_element()
            } else if let Some(err) = &modal.selected_error {
                div()
                    .id("versions-preview")
                    .debug_selector(|| "versions-preview".into())
                    .flex_1()
                    .p(px(16.0))
                    .text_color(self.tokens.spell)
                    .child(SharedString::from(err.clone()))
                    .into_any_element()
            } else if let Some(loaded) = modal.loaded.as_ref() {
                let mut pane = div()
                    .id("versions-preview")
                    .debug_selector(|| "versions-preview".into())
                    .flex_1()
                    .min_w(px(0.0))
                    .p(px(12.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(2.0));

                let word_label = if loaded.words == 1 {
                    "1 word".to_owned()
                } else {
                    format!("{} words", loaded.words)
                };
                let diff_summary = if loaded.diff.added == 0 && loaded.diff.removed == 0 {
                    "Matches current note".to_owned()
                } else {
                    format!(
                        "+{} / -{} lines vs current",
                        loaded.diff.added, loaded.diff.removed
                    )
                };
                pane = pane.child(
                    div()
                        .pb(px(8.0))
                        .mb(px(6.0))
                        .border_b_1()
                        .border_color(self.tokens.rule)
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_size(px(11.0))
                        .text_color(self.tokens.dim)
                        .child(SharedString::from(format!("{word_label} · {diff_summary}")))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .id("versions-mode-diff")
                                        .debug_selector(|| "versions-mode-diff".into())
                                        .role(Role::Button)
                                        .cursor_pointer()
                                        .text_color(if modal.view_mode == VersionViewMode::Diff {
                                            self.tokens.ink
                                        } else {
                                            self.tokens.dim
                                        })
                                        .font_weight(if modal.view_mode == VersionViewMode::Diff {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .child("Diff")
                                        .on_click(cx.listener(|note, _, _, cx| {
                                            if let Some(m) = note.versions_modal.as_mut() {
                                                m.view_mode = VersionViewMode::Diff;
                                                cx.notify();
                                            }
                                        })),
                                )
                                .child(
                                    div()
                                        .id("versions-mode-full")
                                        .debug_selector(|| "versions-mode-full".into())
                                        .role(Role::Button)
                                        .cursor_pointer()
                                        .text_color(if modal.view_mode == VersionViewMode::Full {
                                            self.tokens.ink
                                        } else {
                                            self.tokens.dim
                                        })
                                        .font_weight(if modal.view_mode == VersionViewMode::Full {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .child("Full")
                                        .on_click(cx.listener(|note, _, _, cx| {
                                            if let Some(m) = note.versions_modal.as_mut() {
                                                m.view_mode = VersionViewMode::Full;
                                                cx.notify();
                                            }
                                        })),
                                ),
                        ),
                );

                match modal.view_mode {
                    VersionViewMode::Diff => {
                        if loaded.diff.rows.is_empty() {
                            pane = pane.child(
                                div()
                                    .py(px(8.0))
                                    .text_color(self.tokens.mid)
                                    .child("No line differences from the current note."),
                            );
                        } else {
                            for row in &loaded.diff.rows {
                                let (prefix, text_color, bg_color) = match row.kind {
                                    DiffKind::Added => (
                                        "+ ",
                                        self.tokens.accent,
                                        Some(self.tokens.accent.opacity(0.10)),
                                    ),
                                    DiffKind::Removed => (
                                        "- ",
                                        self.tokens.spell,
                                        Some(self.tokens.spell.opacity(0.10)),
                                    ),
                                    DiffKind::Context => ("  ", self.tokens.mid, None),
                                    DiffKind::Separator => {
                                        ("", self.tokens.dim, Some(self.tokens.code_bg))
                                    }
                                };
                                let mut line_el = div()
                                    .px(px(6.0))
                                    .py(px(1.0))
                                    .rounded(px(3.0))
                                    .text_color(text_color)
                                    .child(SharedString::from(format!("{prefix}{}", row.text)));
                                if let Some(bg) = bg_color {
                                    line_el = line_el.bg(bg);
                                }
                                pane = pane.child(line_el);
                            }
                            if loaded.diff.truncated {
                                pane = pane.child(
                                    div()
                                        .pt(px(8.0))
                                        .text_size(px(11.0))
                                        .text_color(self.tokens.dim)
                                        .child(SharedString::from(format!(
                                            "Showing first {MAX_DISPLAY_LINES} of {} diff lines…",
                                            loaded.diff.total_rows
                                        ))),
                                );
                            }
                        }
                    }
                    VersionViewMode::Full => {
                        for line in &loaded.preview_lines {
                            pane = pane.child(div().px(px(4.0)).text_color(self.tokens.ink).child(
                                SharedString::from(if line.is_empty() {
                                    " ".to_owned()
                                } else {
                                    line.clone()
                                }),
                            ));
                        }
                        if loaded.preview_truncated {
                            pane = pane.child(
                                div()
                                    .pt(px(8.0))
                                    .text_size(px(11.0))
                                    .text_color(self.tokens.dim)
                                    .child(SharedString::from(format!(
                                        "Showing first {MAX_DISPLAY_LINES} of {} lines…",
                                        loaded.total_preview_lines
                                    ))),
                            );
                        }
                    }
                }
                pane.into_any_element()
            } else {
                div()
                    .id("versions-preview")
                    .debug_selector(|| "versions-preview".into())
                    .flex_1()
                    .p(px(16.0))
                    .into_any_element()
            };
            div()
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .child(sidebar)
                .child(preview_pane)
                .into_any_element()
        };

        let can_restore = modal
            .loaded
            .as_ref()
            .is_some_and(|loaded| loaded.index == modal.selected);

        Some(
            div()
                .id("versions-backdrop")
                .debug_selector(|| "versions-backdrop".into())
                .occlude()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .p(px(24.0))
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(|note, _: &MouseDownEvent, window, cx| {
                        note.versions_modal = None;
                        note.focus_editor(window, cx);
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .id("versions-modal")
                        .key_context("VersionsModal")
                        .debug_selector(|| "versions-modal".into())
                        .occlude()
                        .track_focus(&modal.focus_handle)
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation();
                        })
                        .capture_key_down(cx.listener(Self::on_versions_key_down))
                        .w_full()
                        .max_w(px(680.0))
                        .h(px(420.0))
                        .rounded(px(8.0))
                        .bg(self.tokens.paper)
                        .border_1()
                        .border_color(self.tokens.rule)
                        .font_family("IBM Plex Mono")
                        .text_size(px(12.0))
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .child(
                            div()
                                .px(px(16.0))
                                .py(px(10.0))
                                .border_b_1()
                                .border_color(self.tokens.rule)
                                .bg(self.tokens.code_bg)
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_color(self.tokens.ink)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(SharedString::from(format!(
                                            "Versions — {}",
                                            modal.note_title
                                        ))),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_3()
                                        .when(can_restore, |row| {
                                            row.child(
                                                div()
                                                    .id("versions-restore")
                                                    .debug_selector(|| "versions-restore".into())
                                                    .role(Role::Button)
                                                    .cursor_pointer()
                                                    .text_color(self.tokens.accent)
                                                    .child("Restore")
                                                    .on_click(cx.listener(
                                                        |note, _, window, cx| {
                                                            note.restore_selected_version(
                                                                window, cx,
                                                            );
                                                        },
                                                    )),
                                            )
                                        })
                                        .child(
                                            div()
                                                .id("versions-close")
                                                .debug_selector(|| "versions-close".into())
                                                .role(Role::Button)
                                                .cursor_pointer()
                                                .text_color(self.tokens.dim)
                                                .child("Close")
                                                .on_click(cx.listener(|note, _, window, cx| {
                                                    note.versions_modal = None;
                                                    note.focus_editor(window, cx);
                                                    cx.notify();
                                                })),
                                        ),
                                ),
                        )
                        .child(body),
                )
                .into_any_element(),
        )
    }
}
