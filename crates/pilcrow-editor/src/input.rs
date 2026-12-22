//! The platform text-input surface: GPUI's `EntityInputHandler` for the
//! page - UTF-16 ranges, marked (IME) text, and replacement. Every byte
//! change funnels into `replace_range` or the composition helpers in the
//! crate root, so undo grouping and `EditorEvent::Edited` stay in one
//! place. Split from `lib.rs`.

use super::*;

fn find_byte_range_from_utf16(value: &str, range: Range<usize>) -> Range<usize> {
    let len = value.encode_utf16().count();
    let start_byte = EditorView::offset_from_utf16(value, range.start.min(len));
    let end_byte = EditorView::offset_from_utf16(value, range.end.min(len));
    let mut start = grapheme_at_or_before(value, start_byte);
    let mut end = if range.start == range.end {
        start
    } else {
        grapheme_at_or_after(value, end_byte)
    };
    if start > end {
        std::mem::swap(&mut start, &mut end);
    }
    start..end
}

impl EntityInputHandler for EditorView {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        if self.reading {
            return None;
        }
        if let Some(find) = self.find.as_ref().filter(|find| find.editing) {
            let value = find.value();
            let range = find_byte_range_from_utf16(value, range_utf16);
            actual_range.replace(
                Self::offset_to_utf16(value, range.start)..Self::offset_to_utf16(value, range.end),
            );
            return Some(value[range].to_owned());
        }
        let range = self.byte_range_from_utf16(range_utf16);
        actual_range.replace(
            Self::offset_to_utf16(self.buffer.text(), range.start)
                ..Self::offset_to_utf16(self.buffer.text(), range.end),
        );
        Some(self.buffer.text()[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        if let Some(find) = self.find.as_ref().filter(|find| find.editing) {
            let value = find.value();
            let range = find.selection_range();
            return Some(UTF16Selection {
                range: Self::offset_to_utf16(value, range.start)
                    ..Self::offset_to_utf16(value, range.end),
                reversed: find.is_reversed(),
            });
        }
        let start = self.selection_start();
        let end = self.selection_end();
        Some(UTF16Selection {
            range: Self::offset_to_utf16(self.buffer.text(), start)
                ..Self::offset_to_utf16(self.buffer.text(), end),
            reversed: self.anchor.is_some_and(|anchor| anchor > self.caret),
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.reading {
            return;
        }
        if let Some(find) = self.find.as_mut().filter(|find| find.editing) {
            let range = find_byte_range_from_utf16(find.value(), range_utf16);
            if find.finish_composition() {
                window.notify_text_input_changed(&self.focus_handle);
            }
            find.set_selection((range.start < range.end).then_some(range.start), range.end);
            window.notify_text_selection_changed(&self.focus_handle);
            cx.notify();
            return;
        }
        let range = self.byte_range_from_utf16(range_utf16);
        self.commit_composition(window, cx);
        self.history.break_group();
        self.anchor = (range.start < range.end).then_some(range.start);
        self.caret = range.end;
        self.desired_x = None;
        self.reveal_caret();
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        if let Some(find) = self.find.as_ref().filter(|find| find.editing) {
            let value = find.value();
            return Some(if value.is_ascii() {
                value.len()
            } else {
                value.encode_utf16().count()
            });
        }
        let text = self.buffer.text();
        Some(if text.is_ascii() {
            text.len()
        } else {
            text.encode_utf16().count()
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        if let Some(find) = self.find.as_ref().filter(|find| find.editing) {
            let comp_matches = find
                .composition
                .as_ref()
                .is_none_or(|comp| comp.field == find.field);
            if !comp_matches {
                return None;
            }
            return find.marked.as_ref().map(|range| {
                let value = find.value();
                Self::offset_to_utf16(value, range.start)..Self::offset_to_utf16(value, range.end)
            });
        }
        self.marked.as_ref().map(|range| {
            Self::offset_to_utf16(self.buffer.text(), range.start)
                ..Self::offset_to_utf16(self.buffer.text(), range.end)
        })
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(find) = self.find.as_mut().filter(|find| find.editing) {
            if find.finish_composition() {
                window.notify_text_input_changed(&self.focus_handle);
                window.notify_text_selection_changed(&self.focus_handle);
            }
            cx.notify();
            return;
        }
        let had_composition = self.composition.is_some() || self.marked.is_some();
        let changed = self.finish_composition();
        self.marked = None;
        self.history.break_group();
        if had_composition {
            window.notify_text_input_changed(&self.focus_handle);
            cx.emit(EditorEvent::CompositionEnded);
        }
        if changed {
            window.notify_text_selection_changed(&self.focus_handle);
        }
        cx.notify();
    }

    fn paste(&mut self, item: ClipboardItem, window: &mut Window, cx: &mut Context<Self>) {
        if self.reading {
            return;
        }
        if self.find.as_ref().is_some_and(|find| find.editing) {
            if let Some(text) = item.text() {
                self.insert_find_text(&text, window, cx);
            }
            return;
        }
        if let Some(text) = item.text() {
            self.paste_text(&text, window, cx);
        }
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.reading {
            return;
        }
        if self.find.as_ref().is_some_and(|find| find.editing) {
            let Some(find) = self.find.as_mut() else {
                return;
            };
            let normalized = FindState::normalize_for_field(find.field, text);
            if find
                .composition
                .as_ref()
                .is_some_and(|comp| comp.committed || comp.field != find.field)
            {
                find.finish_composition();
            }
            if let (Some(range), Some(comp)) = (range_utf16.as_ref(), find.composition.as_ref()) {
                let range = find_byte_range_from_utf16(find.value(), range.clone());
                let mut start =
                    boundary_at_or_before(find.value(), range.start.min(find.value().len()));
                let mut end =
                    boundary_at_or_before(find.value(), range.end.min(find.value().len()));
                if start > end {
                    std::mem::swap(&mut start, &mut end);
                }
                let comp_end = comp.start.saturating_add(comp.current_len);
                if start < comp.start || end > comp_end {
                    find.finish_composition();
                }
            }
            let query_changed = if find
                .composition
                .as_ref()
                .is_some_and(|comp| comp.field == find.field)
            {
                if normalized.is_empty() {
                    let deletion = range_utf16
                        .map(|range| find_byte_range_from_utf16(find.value(), range))
                        .or_else(|| find.marked.clone());
                    if let Some(range) = deletion {
                        let removed = find.replace_range(range, "");
                        if let Some(comp) = find.composition.as_mut() {
                            comp.current_len =
                                comp.current_len.saturating_sub(removed.end - removed.start);
                            comp.committed = false;
                        }
                        find.marked = None;
                        find.replaced_document = false;
                        find.field == FindField::Query
                    } else {
                        find.cancel_composition()
                    }
                } else {
                    let range = range_utf16
                        .map(|range| find_byte_range_from_utf16(find.value(), range))
                        .or_else(|| find.marked.clone())
                        .unwrap_or_else(|| {
                            find.composition.as_ref().map_or(0..0, |comp| {
                                comp.start..comp.start.saturating_add(comp.current_len)
                            })
                        });
                    let replaced = find.replace_range(range, &normalized);
                    if let Some(comp) = find.composition.as_mut() {
                        comp.current_len = comp
                            .current_len
                            .saturating_add(normalized.len())
                            .saturating_sub(replaced.end - replaced.start);
                        comp.committed = true;
                    }
                    find.marked = None;
                    find.replaced_document = false;
                    find.field == FindField::Query
                }
            } else if normalized.is_empty() {
                if let Some(range) = range_utf16 {
                    let range = find_byte_range_from_utf16(find.value(), range);
                    find.replace_range(range, "");
                    find.replaced_document = false;
                    find.field == FindField::Query
                } else {
                    return;
                }
            } else {
                let range = range_utf16
                    .map(|range| find_byte_range_from_utf16(find.value(), range))
                    .unwrap_or_else(|| find.selection_range());
                find.replace_range(range, &normalized);
                find.replaced_document = false;
                find.field == FindField::Query
            };
            let field = find.field;
            self.reset_find_geometry_if_empty(field);
            if query_changed {
                self.refresh_find(true, Some(window), cx);
            } else {
                cx.notify();
            }
            window.notify_text_input_changed(&self.focus_handle);
            window.notify_text_selection_changed(&self.focus_handle);
            return;
        }
        let text = text.replace("\r\n", "\n");

        // A second call after a commit means the platform skipped unmark.
        // Record the composition before treating this as a new edit.
        if self
            .composition
            .as_ref()
            .is_some_and(|range| range.committed)
        {
            let changed = self.finish_composition();
            cx.emit(EditorEvent::CompositionEnded);
            if changed {
                window.notify_text_selection_changed(&self.focus_handle);
            }
        }

        if let (Some(range), Some(comp)) = (range_utf16.as_ref(), self.composition.as_ref()) {
            let range = self.byte_range_from_utf16(range.clone());
            let mut start = boundary_at_or_before(self.buffer.text(), range.start);
            let mut end = boundary_at_or_before(self.buffer.text(), range.end);
            if start > end {
                std::mem::swap(&mut start, &mut end);
            }
            let comp_end = comp.start.saturating_add(comp.current_len);
            if start < comp.start || end > comp_end {
                let changed = self.finish_composition();
                cx.emit(EditorEvent::CompositionEnded);
                if changed {
                    window.notify_text_selection_changed(&self.focus_handle);
                }
            }
        }

        if self.composition.is_some() {
            // This is the commit of the live composition. Keep the composition
            // until unmark so the preedit and its final text stay one step.
            if text.is_empty() {
                // Linux IMEs send an empty replacement for DeleteText. An
                // explicit range (or the marked range) is a deletion of the
                // preedit, not a cancel; only an unranged empty replacement is
                // the cancel path.
                let deletion = range_utf16
                    .map(|range| self.byte_range_from_utf16(range))
                    .or_else(|| self.marked.clone());
                if let Some(range) = deletion {
                    let mut start = boundary_at_or_before(self.buffer.text(), range.start);
                    let mut end = boundary_at_or_before(self.buffer.text(), range.end);
                    if start > end {
                        std::mem::swap(&mut start, &mut end);
                    }
                    let old_revision = self.buffer.revision();
                    let removed = end - start;
                    self.caret = self.buffer.replace(start..end, "");
                    if let Some(composition) = self.composition.as_mut() {
                        composition.current_len = composition.current_len.saturating_sub(removed);
                        composition.committed = false;
                    }
                    self.invalidate_after_edit(old_revision, start, end, start, cx);
                    self.anchor = None;
                    self.marked = None;
                    self.desired_x = None;
                    self.reveal_caret();
                    window.notify_text_input_changed(&self.focus_handle);
                    window.notify_text_selection_changed(&self.focus_handle);
                    cx.notify();
                    return;
                }
                self.cancel_composition(cx);
                self.history.break_group();
                self.desired_x = None;
                self.reveal_caret();
                window.notify_text_input_changed(&self.focus_handle);
                window.notify_text_selection_changed(&self.focus_handle);
                cx.notify();
                return;
            }
            let (start, end) = self
                .composition
                .as_ref()
                .map(|composition| {
                    range_utf16
                        .map(|range| self.byte_range_from_utf16(range))
                        .or_else(|| self.marked.clone())
                        .unwrap_or_else(|| {
                            composition.start
                                ..composition.start.saturating_add(composition.current_len)
                        })
                })
                .map(|range| {
                    let mut start = boundary_at_or_before(self.buffer.text(), range.start);
                    let mut end = boundary_at_or_before(self.buffer.text(), range.end);
                    if start > end {
                        std::mem::swap(&mut start, &mut end);
                    }
                    (start, end)
                })
                .unwrap_or((0, 0));
            let old_revision = self.buffer.revision();
            self.caret = self.buffer.replace(start..end, &text);
            if let Some(composition) = self.composition.as_mut() {
                composition.current_len = composition
                    .current_len
                    .saturating_add(text.len())
                    .saturating_sub(end - start);
                composition.committed = true;
            }
            self.invalidate_after_edit(old_revision, start, end, start + text.len(), cx);
            self.anchor = None;
            self.marked = None;
            self.desired_x = None;
            self.reveal_caret();
            window.notify_text_input_changed(&self.focus_handle);
            window.notify_text_selection_changed(&self.focus_handle);
            cx.notify();
            return;
        }

        if text.is_empty() {
            if let Some(range) = range_utf16 {
                let range = self.byte_range_from_utf16(range);
                self.replace_range(range, "", EditGroup::Delete, window, cx);
            }
            return;
        }
        let sel_start = self.selection_start();
        let sel_end = self.selection_end();
        if sel_start < sel_end
            && matches!(text.as_str(), "*" | "_" | "`" | "~" | "\"")
            && range_utf16
                .as_ref()
                .is_none_or(|r| self.byte_range_from_utf16(r.clone()) == (sel_start..sel_end))
        {
            let reversed = self.anchor.is_some_and(|anchor| anchor > self.caret);
            let selected = self.buffer.text()[sel_start..sel_end].to_owned();
            let delimiter = if text == "~" { "~~" } else { text.as_str() };
            let dlen = delimiter.len();
            let wrapped = format!("{delimiter}{selected}{delimiter}");
            self.replace_range(sel_start..sel_end, &wrapped, EditGroup::Other, window, cx);
            let inner_start = sel_start + dlen;
            let inner_end = inner_start + selected.len();
            let (anchor, caret) = if reversed {
                (inner_end, inner_start)
            } else {
                (inner_start, inner_end)
            };
            self.anchor = Some(anchor);
            self.caret = caret;
            self.history.set_last_selection_after(Some((anchor, caret)));
            self.reveal_caret();
            window.notify_text_selection_changed(&self.focus_handle);
            cx.notify();
            return;
        }
        let range = range_utf16
            .map(|range| self.byte_range_from_utf16(range))
            .unwrap_or_else(|| self.selection_start()..self.selection_end());
        self.replace_range(range, &text, EditGroup::Typing, window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range_utf16: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.reading {
            return;
        }
        if self.find.as_ref().is_some_and(|find| find.editing) {
            let Some(find) = self.find.as_mut() else {
                return;
            };
            let normalized = FindState::normalize_for_field(find.field, new_text);
            if find
                .composition
                .as_ref()
                .is_some_and(|comp| comp.committed || comp.field != find.field)
            {
                find.finish_composition();
            }
            if normalized.is_empty() {
                let field = find.field;
                let query_changed = if find.composition.is_some() {
                    find.cancel_composition()
                } else {
                    find.marked = None;
                    false
                };
                self.reset_find_geometry_if_empty(field);
                if query_changed {
                    self.refresh_find(true, Some(window), cx);
                } else {
                    cx.notify();
                }
                window.notify_text_input_changed(&self.focus_handle);
                window.notify_text_selection_changed(&self.focus_handle);
                return;
            }
            let range = _range_utf16
                .map(|range| find_byte_range_from_utf16(find.value(), range))
                .or_else(|| find.marked.clone())
                .unwrap_or_else(|| find.selection_range());
            let mut start =
                boundary_at_or_before(find.value(), range.start.min(find.value().len()));
            let mut end = boundary_at_or_before(find.value(), range.end.min(find.value().len()));
            if start > end {
                std::mem::swap(&mut start, &mut end);
            }
            if let Some(comp) = find.composition.as_ref()
                && (start < comp.start || end > comp.start.saturating_add(comp.current_len))
            {
                find.finish_composition();
            }
            if find.composition.is_none() {
                let cursor_before = find.field_cursor(find.field);
                let anchor_before = find.anchor();
                let original = find.value()[start..end].to_owned();
                find.composition = Some(FindComposition {
                    field: find.field,
                    start,
                    original,
                    current_len: end - start,
                    cursor_before,
                    anchor_before,
                    committed: false,
                });
            }
            find.replace_range(start..end, &normalized);
            if let Some(comp) = find.composition.as_mut() {
                comp.current_len = comp
                    .current_len
                    .saturating_add(normalized.len())
                    .saturating_sub(end - start);
                comp.committed = false;
            }
            find.marked = Some(start..start + normalized.len());
            if let Some(selected) = _new_selected_range {
                let rel = find_byte_range_from_utf16(&normalized, selected);
                let abs_start = start + rel.start;
                let abs_end = start + rel.end;
                find.set_selection((abs_start < abs_end).then_some(abs_start), abs_end);
            }
            find.replaced_document = false;
            let query_changed = find.field == FindField::Query;
            if query_changed {
                self.refresh_find(true, Some(window), cx);
            } else {
                cx.notify();
            }
            window.notify_text_input_changed(&self.focus_handle);
            window.notify_text_selection_changed(&self.focus_handle);
            return;
        }
        let new_text = new_text.replace("\r\n", "\n");
        let (range_utf16, new_selected_range) = (_range_utf16, _new_selected_range);

        if self
            .composition
            .as_ref()
            .is_some_and(|range| range.committed)
        {
            self.finish_composition();
            cx.emit(EditorEvent::CompositionEnded);
        }

        if new_text.is_empty() {
            if self.composition.is_some() {
                // An empty mark is a cancel: put the page back exactly as it
                // was and record nothing.
                self.cancel_composition(cx);
            } else {
                self.marked = None;
            }
            self.history.break_group();
            self.desired_x = None;
            self.reveal_caret();
            window.notify_text_input_changed(&self.focus_handle);
            window.notify_text_selection_changed(&self.focus_handle);
            cx.notify();
            return;
        }

        let mut range = range_utf16
            .map(|range| self.byte_range_from_utf16(range))
            .or_else(|| self.marked.clone())
            .unwrap_or_else(|| self.selection_start()..self.selection_end());
        if range.start > range.end {
            std::mem::swap(&mut range.start, &mut range.end);
        }
        let mut start = boundary_at_or_before(self.buffer.text(), range.start);
        let mut end = boundary_at_or_before(self.buffer.text(), range.end);
        if start > end {
            std::mem::swap(&mut start, &mut end);
        }

        if let Some(comp) = self.composition.as_ref()
            && (start < comp.start || end > comp.start.saturating_add(comp.current_len))
        {
            let changed = self.finish_composition();
            cx.emit(EditorEvent::CompositionEnded);
            if changed {
                window.notify_text_selection_changed(&self.focus_handle);
            }
        }

        let selection_before = self.selection_snapshot();
        if self.composition.is_none() {
            self.composition = Some(Composition {
                start,
                original: self.buffer.text()[start..end].to_owned(),
                current_len: end - start,
                selection_before,
                committed: false,
            });
        }

        let old_revision = self.buffer.revision();
        self.caret = self.buffer.replace(start..end, &new_text);
        if let Some(composition) = self.composition.as_mut() {
            composition.current_len = composition
                .current_len
                .saturating_add(new_text.len())
                .saturating_sub(end - start);
            composition.committed = false;
        }
        self.invalidate_after_edit(old_revision, start, end, start + new_text.len(), cx);
        self.anchor = None;
        self.marked = Some(start..start + new_text.len());
        if let Some(selected) = new_selected_range {
            let selected_start = grapheme_at_or_before(
                &new_text,
                Self::offset_from_utf16(&new_text, selected.start),
            );
            let selected_end =
                grapheme_at_or_after(&new_text, Self::offset_from_utf16(&new_text, selected.end));
            let selected_start = start + selected_start;
            let selected_end = start + selected_end;
            self.anchor = (selected_start < selected_end).then_some(selected_start);
            self.caret = selected_end;
        }
        self.desired_x = None;
        self.reveal_caret();
        window.notify_text_input_changed(&self.focus_handle);
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        _bounds: Bounds<Pixels>,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        if let Some((field, value)) = self
            .find
            .as_ref()
            .filter(|find| find.editing)
            .map(|find| (find.field, find.value().to_owned()))
        {
            if value.is_empty() {
                let bounds = self.find_geometry.borrow()[field.index()].bounds?;
                return Some(Bounds::new(
                    bounds.origin,
                    size(CARET_WIDTH, bounds.size.height),
                ));
            }
            let (bounds, shaped, scroll_x) =
                self.fresh_find_geometry(field, &value, true, window)?;
            let offset = find_byte_range_from_utf16(&value, range_utf16).start;
            let max_x = (bounds.right() - CARET_WIDTH).max(bounds.left());
            let x =
                (bounds.left() + shaped.x_for_index(offset) - scroll_x).clamp(bounds.left(), max_x);
            return Some(Bounds::new(
                point(x, bounds.top()),
                size(CARET_WIDTH, bounds.size.height),
            ));
        }
        if !self.layout_is_current() {
            return None;
        }
        let range = self.byte_range_from_utf16(range_utf16);
        let Some(line) = line_geometry_for_offset(&self.blocks, &self.last_lines, range.start)
        else {
            // A blank line or rule has no shaped geometry; the candidate
            // window belongs where the caret sits.
            let layout = self.layout.as_ref()?;
            let bounds = self.last_bounds?;
            let block_index = block_index_for_offset(&self.blocks, range.start);
            let (x_offset, y, h) = self.empty_block_caret_band(layout, block_index)?;
            let top = bounds.top() + HEAD_PX + px(y) - px(self.scroll);
            if top + px(h) <= bounds.top() + HEAD_PX || top >= bounds.bottom() {
                return None;
            }
            return Some(Bounds::new(
                point(self.page_left(bounds) + px(x_offset), top),
                size(CARET_WIDTH, px(h)),
            ));
        };
        if !self.in_viewport(line) {
            return None;
        }
        let local = range
            .start
            .saturating_sub(line.start)
            .min(line.end - line.start);
        let x = line.shaped.x_for_index(local);
        Some(Bounds::new(
            point(line.bounds.left() + x, line.bounds.top()),
            size(CARET_WIDTH, px(line.h)),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: gpui::Point<Pixels>,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        if let Some((field, value)) = self
            .find
            .as_ref()
            .filter(|find| find.editing)
            .map(|find| (find.field, find.value().to_owned()))
        {
            let bounds = self.find_geometry.borrow()[field.index()].bounds?;
            if !bounds.contains(&point) {
                return None;
            }
            if value.is_empty() {
                return Some(0);
            }
            let (bounds, shaped, scroll_x) =
                self.fresh_find_geometry(field, &value, false, window)?;
            let local_x = (point.x - bounds.left() + scroll_x).max(px(0.0));
            let offset = closest_grapheme_index(&shaped, &value, local_x);
            return Some(Self::offset_to_utf16(&value, offset));
        }
        let offset = self.hit_test_offset(point)?;
        Some(Self::offset_to_utf16(self.buffer.text(), offset))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        _bounds: Bounds<Pixels>,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        if let Some((field, value)) = self
            .find
            .as_ref()
            .filter(|find| find.editing)
            .map(|find| (find.field, find.value().to_owned()))
        {
            if value.is_empty() {
                return Vec::new();
            }
            let range = find_byte_range_from_utf16(&value, range_utf16);
            if range.start >= range.end {
                return Vec::new();
            }
            let Some((bounds, shaped, scroll_x)) =
                self.fresh_find_geometry(field, &value, true, window)
            else {
                return Vec::new();
            };
            let raw_x0 = bounds.left() + shaped.x_for_index(range.start) - scroll_x;
            let raw_x1 = bounds.left() + shaped.x_for_index(range.end) - scroll_x;
            let x0 = raw_x0.max(bounds.left());
            let x1 = raw_x1.min(bounds.right());
            if x1 <= x0 {
                return Vec::new();
            }
            return vec![Bounds::new(
                point(x0, bounds.top()),
                size((x1 - x0).max(px(1.0)), bounds.size.height),
            )];
        }
        if !self.layout_is_current() {
            return Vec::new();
        }
        let range = self.byte_range_from_utf16(range_utf16);
        let mut quads = Vec::new();
        for line in self.last_lines.iter().filter(|line| !line.rule) {
            let from = range.start.max(line.start);
            let to = range.end.min(line.end);
            if from >= to {
                continue;
            }
            let x0 = line.shaped.x_for_index(from - line.start);
            let x1 = line.shaped.x_for_index(to - line.start);
            quads.push(Bounds::new(
                point(line.bounds.left() + x0, line.bounds.top()),
                size((x1 - x0).max(px(1.0)), px(line.h)),
            ));
        }
        quads
    }
}
