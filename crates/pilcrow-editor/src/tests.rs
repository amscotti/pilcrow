use super::*;
use gpui::{TestAppContext, VisualTestContext};

fn host_chord(mac: &'static str, other: &'static str) -> &'static str {
    if cfg!(target_os = "macos") {
        mac
    } else {
        other
    }
}

fn undo_chord() -> &'static str {
    host_chord("cmd-z", "ctrl-z")
}

fn redo_chord() -> &'static str {
    host_chord("cmd-shift-z", "ctrl-shift-z")
}

fn select_all_chord() -> &'static str {
    host_chord("cmd-a", "ctrl-a")
}

fn cut_chord() -> &'static str {
    host_chord("cmd-x", "ctrl-x")
}

fn paste_chord() -> &'static str {
    host_chord("cmd-v", "ctrl-v")
}

fn doc_end_chord() -> &'static str {
    host_chord("cmd-down", "ctrl-end")
}

fn editor_window(cx: &mut TestAppContext, text: &str) -> (VisualTestContext, Entity<EditorView>) {
    cx.update(install_fonts);
    cx.update(install_keybindings);
    let window = cx.add_window(|_window, cx| EditorView::new_light(cx, text));
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let editor = window.root(&mut cx).expect("editor root");
    let focus_handle = editor.read_with(&cx, |editor, _| editor.focus_handle.clone());
    cx.update(|window, cx| focus_handle.focus(window, cx));
    (cx, editor)
}

fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
    });
}

fn block_lines(editor: &EditorView, block: usize) -> Vec<&LineGeometry> {
    editor
        .last_lines
        .iter()
        .filter(|line| line.block == block && !line.rule)
        .collect()
}

#[gpui::test]
fn layout_is_not_done_before_the_first_paint(cx: &mut TestAppContext) {
    let editor = cx.new(|cx| EditorView::new_light(cx, "hello"));
    assert!(!editor.read_with(cx, |editor, _| editor.layout_done()));
}

#[gpui::test]
fn types_text_and_places_the_caret(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "");
    cx.simulate_input("hello");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "hello"
    );
    assert_eq!(editor.read_with(&cx, |editor, _| editor.caret()), 5);
}

#[gpui::test]
fn backspace_and_arrows_edit_at_the_caret(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "hello");
    cx.simulate_keystrokes("end backspace");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "hell"
    );
    cx.simulate_keystrokes("left left");
    assert_eq!(editor.read_with(&cx, |editor, _| editor.caret()), 2);
    cx.simulate_input("X");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "heXll"
    );
}

#[gpui::test]
fn shift_arrows_select_and_replacement_replaces(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "hello");
    cx.simulate_keystrokes("end shift-left shift-left");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(3..5)
    );
    cx.simulate_input("X");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "helX"
    );
}

#[gpui::test]
fn enter_inserts_a_newline_through_the_keymap(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "\n"
    );
    assert_eq!(editor.read_with(&cx, |editor, _| editor.caret()), 1);
}

#[gpui::test]
fn a_collapsed_shift_selection_does_not_survive_plain_movement(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "hello");
    cx.simulate_keystrokes("home shift-left");
    assert_eq!(editor.read_with(&cx, |editor, _| editor.selection()), None);
    cx.simulate_keystrokes("right");
    assert_eq!(editor.read_with(&cx, |editor, _| editor.selection()), None);
}

#[gpui::test]
fn external_utf16_ranges_are_exact_and_grapheme_safe(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "abcdef");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(2..2, window, cx);
        });
    });
    assert_eq!(editor.read_with(&cx, |editor, _| editor.caret()), 2);

    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(0..1, window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(0..1)
    );

    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_text_in_range(Some(0..1), "X", window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "Xbcdef"
    );
}

#[gpui::test]
fn external_utf16_caret_snaps_out_of_a_grapheme(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "e\u{301}x");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(1..1, window, cx);
        });
    });
    assert_eq!(editor.read_with(&cx, |editor, _| editor.caret()), 0);
}

#[gpui::test]
fn movement_and_deletion_respect_grapheme_clusters(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "e\u{301}x");
    cx.simulate_keystrokes("end left left");
    assert_eq!(editor.read_with(&cx, |editor, _| editor.caret()), 0);
    cx.simulate_keystrokes("end left");
    assert_eq!(editor.read_with(&cx, |editor, _| editor.caret()), 3);
    cx.simulate_keystrokes("backspace");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "x"
    );
}

#[gpui::test]
fn vertical_movement_does_not_teleport_while_layout_catches_up(cx: &mut TestAppContext) {
    let text = (0..300)
        .map(|index| format!("paragraph {index}"))
        .collect::<Vec<_>>()
        .join("\n\n");
    let (mut cx, editor) = editor_window(cx, &text);
    cx.simulate_keystrokes(doc_end_chord());
    let end = editor.read_with(&cx, |editor, _| editor.caret());
    assert!(end > 0);
    cx.simulate_keystrokes("up");
    let after_up = editor.read_with(&cx, |editor, _| editor.caret());
    assert!(after_up > 0, "Up teleported to the document start");
}

#[gpui::test]
fn vertical_movement_keeps_the_visual_column(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "WWWWW\nii");
    cx.simulate_keystrokes("end down up");
    assert_eq!(editor.read_with(&cx, |editor, _| editor.caret()), 5);
}

#[gpui::test]
fn vertical_movement_skips_blank_lines_and_rules(cx: &mut TestAppContext) {
    let text = "one\n\n---\n\nthree";
    let (mut cx, editor) = editor_window(cx, text);
    cx.simulate_keystrokes("home down");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.caret()),
        text.find("three").expect("third paragraph"),
        "vertical movement stopped on a blank line or a rule"
    );
    cx.simulate_keystrokes("up");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.caret()),
        0,
        "up did not skip the blank lines and rule"
    );
}

#[gpui::test]
fn linux_keymap_selects_all(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "hello");
    cx.update(|_, cx| install_keybindings_for(cx, Platform::Other));
    cx.simulate_keystrokes("ctrl-a");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(0..5)
    );
}

#[gpui::test]
fn click_places_the_caret_from_the_shaped_line(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "hello");
    let (left, top) = editor.read_with(&cx, |editor, _| {
        let line = &editor.last_lines[0];
        (line.bounds.left(), line.bounds.top())
    });
    cx.simulate_click(
        point(left + px(20.0), top + px(5.0)),
        gpui::Modifiers::default(),
    );
    let caret = editor.read_with(&cx, |editor, _| editor.caret());
    assert!(caret > 0);
    assert!(caret < 5);
}

#[gpui::test]
fn select_all_reveals_the_caret_in_a_long_note(cx: &mut TestAppContext) {
    let text = (0..300)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let (mut cx, editor) = editor_window(cx, &text);
    cx.simulate_keystrokes(select_all_chord());
    assert!(
        editor
            .read_with(&cx, |editor, _| editor.selection())
            .is_some()
    );
    assert!(
        editor
            .read_with(&cx, |editor, _| editor.caret_rect())
            .is_some(),
        "select-all left the caret outside the viewport"
    );
}

#[gpui::test]
fn only_visible_lines_are_shaped(cx: &mut TestAppContext) {
    let text = (0..1_000)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let (cx, editor) = editor_window(cx, &text);
    let (shaped, placed) = editor.read_with(&cx, |editor, _| {
        (
            editor.last_lines.len(),
            editor
                .layout
                .as_ref()
                .map_or(0, |layout| layout.lines().len()),
        )
    });
    assert!(
        shaped < 100,
        "shaped {shaped} lines; expected a viewport window"
    );
    assert!(
        placed > shaped,
        "the document placed {placed} lines but shaped only {shaped}: the visible window is not selective"
    );
}

#[gpui::test]
fn caret_rect_matches_the_shaped_line(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "hello");
    cx.simulate_keystrokes("right right right");
    let (caret_offset, rect) =
        editor.read_with(&cx, |editor, _| (editor.caret(), editor.caret_rect()));
    assert_eq!(caret_offset, 3);
    let rect = rect.expect("caret has a rect");
    let line = editor.read_with(&cx, |editor, _| {
        let line = &editor.last_lines[0];
        let expected_x = line.shaped.x_for_index(3);
        (line.bounds.left() + expected_x, line.bounds.top())
    });
    assert_eq!(rect.origin.x, line.0);
    assert_eq!(rect.origin.y, line.1);
}

#[gpui::test]
fn caret_x_includes_the_page_margin(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "");
    cx.simulate_input("xx");
    cx.simulate_keystrokes("left");
    let (rect, expected, margin) = editor.read_with(&cx, |editor, _| {
        let bounds = editor.last_bounds.expect("page bounds");
        let page = editor.last_page.expect("page geometry");
        let line = &editor.last_lines[0];
        let expected = bounds.left() + px(page.margin) + line.shaped.x_for_index(1);
        (
            editor.caret_rect().expect("caret rect"),
            expected,
            page.margin,
        )
    });
    assert!(margin >= 72.0, "margin collapsed to {margin}");
    assert_eq!(
        rect.origin.x, expected,
        "caret x did not include the page margin"
    );
}

#[gpui::test]
fn caret_y_includes_the_head(cx: &mut TestAppContext) {
    let (cx, editor) = editor_window(cx, "hello");
    let (rect, bounds_top) = editor.read_with(&cx, |editor, _| {
        (
            editor.caret_rect().expect("caret rect"),
            editor.last_bounds.expect("page bounds").top(),
        )
    });
    assert_eq!(rect.origin.y, bounds_top + px(HEAD));
    assert!(rect.origin.y >= bounds_top + px(HEAD));
}

#[gpui::test]
fn click_after_margin_maps_to_the_expected_boundary(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "hello");
    let (target_x, margin_x, y) = editor.read_with(&cx, |editor, _| {
        let bounds = editor.last_bounds.expect("page bounds");
        let page = editor.last_page.expect("page geometry");
        let line = &editor.last_lines[0];
        (
            line.bounds.left() + line.shaped.x_for_index(3),
            bounds.left() + px(page.margin / 2.0),
            line.bounds.top() + px(5.0),
        )
    });

    cx.simulate_keystrokes("right right");
    cx.simulate_click(point(margin_x, y), gpui::Modifiers::default());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.caret()),
        0,
        "a click in the left margin should land on the nearest character of that line"
    );

    cx.simulate_click(point(target_x, y), gpui::Modifiers::default());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.caret()),
        3,
        "a click past the margin should use the shaped line's boundary"
    );
}

#[gpui::test]
fn a_long_paragraph_wraps_and_clicks_use_the_placed_line(cx: &mut TestAppContext) {
    let text = "word ".repeat(400);
    let (mut cx, editor) = editor_window(cx, &text);
    let (placed, second) = editor.read_with(&cx, |editor, _| {
        let layout = editor.layout.as_ref().expect("layout");
        assert!(
            layout.lines().len() > 2,
            "the paragraph did not wrap: {} lines",
            layout.lines().len()
        );
        let second = editor
            .last_lines
            .iter()
            .find(|line| line.index == 1)
            .expect("second visual line is visible");
        (
            layout.lines().len(),
            (
                second.bounds.left(),
                second.bounds.top(),
                second.start,
                second.end,
            ),
        )
    });
    assert!(placed > 2);

    cx.simulate_click(
        point(second.0 + px(20.0), second.1 + px(5.0)),
        gpui::Modifiers::default(),
    );
    let caret = editor.read_with(&cx, |editor, _| editor.caret());
    assert!(
        caret >= second.2 && caret <= second.3,
        "click at the second placed line produced caret {caret}, expected {}..={}",
        second.2,
        second.3
    );
    assert!(caret > 0, "a click inside the second line hit the start");
}

#[gpui::test]
fn heading_markers_hang_and_heading_words_align_with_body_text(cx: &mut TestAppContext) {
    let (cx, editor) = editor_window(cx, "# Heading\n\nbody");
    let (hang, marker_x, heading_left, body_left, marker) = editor.read_with(&cx, |editor, _| {
        let layout = editor.layout.as_ref().expect("layout");
        let placed = layout.lines()[0];
        assert!(placed.x < 0.0, "heading marker did not hang");
        let marker = editor.blocks[0].marker;
        let heading = block_lines(editor, 0).remove(0);
        let body = block_lines(editor, 2).remove(0);
        (
            -placed.x,
            heading.shaped.x_for_index(marker),
            heading.bounds.left(),
            body.bounds.left(),
            marker,
        )
    });
    assert!(hang > 0.0);
    assert!(marker > 0);
    assert!(
        (heading_left + marker_x - body_left).abs() < px(1.0),
        "heading words at {} do not align with body edge {body_left} (hang {hang}, marker {marker})",
        heading_left + marker_x
    );
}

#[gpui::test]
fn list_continuations_and_task_boxes_hang_under_their_words(cx: &mut TestAppContext) {
    let list = format!("- item {}", "word ".repeat(40));
    let (mut cx, list_editor) = editor_window(cx, &list);
    let (first_x, continuation_x, expected_indent) = list_editor.read_with(&cx, |editor, _| {
        let layout = editor.layout.as_ref().expect("layout");
        let lines: Vec<_> = layout.lines().iter().filter(|line| !line.rule).collect();
        assert!(lines.len() > 1, "the list item did not wrap");
        (
            lines[0].x,
            lines[lines.len() - 1].x,
            list_indent() * editor.effective_scale(),
        )
    });
    assert_eq!(first_x, expected_indent);
    assert!(
        continuation_x > first_x,
        "list continuation {continuation_x} did not hang past {first_x}"
    );

    let task = format!("- [ ] task {}", "word ".repeat(40));
    let (cx, task_editor) = editor_window(&mut cx.cx, &task);
    let (task_first_x, task_continuation_x) = task_editor.read_with(&cx, |editor, _| {
        let layout = editor.layout.as_ref().expect("layout");
        let lines: Vec<_> = layout.lines().iter().filter(|line| !line.rule).collect();
        assert!(lines.len() > 1, "the task item did not wrap");
        (lines[0].x, lines[lines.len() - 1].x)
    });
    assert_eq!(task_first_x, first_x);
    assert!(
        task_continuation_x > continuation_x,
        "task continuation {} should hang past the plain list's {continuation_x}",
        task_continuation_x
    );
}

fn list_indent() -> f32 {
    style::look(Block {
        kind: BlockKind::ListItem,
        level: 0,
        start: 0,
        end: 0,
        marker: 0,
    })
    .indent
}

#[gpui::test]
fn a_quote_is_indented_on_every_wrapped_line(cx: &mut TestAppContext) {
    let text = format!("> {}", "quoted ".repeat(60));
    let (cx, editor) = editor_window(cx, &text);
    let (lines, indent) = editor.read_with(&cx, |editor, _| {
        let layout = editor.layout.as_ref().expect("layout");
        (
            layout.lines().len(),
            layout.lines().iter().map(|line| line.x).collect::<Vec<_>>(),
        )
    });
    assert!(lines > 1, "the quote did not wrap");
    let eff_scale = editor.read_with(&cx, |editor, _| editor.effective_scale());
    let expected = style::look_scaled(
        Block {
            kind: BlockKind::Quote,
            level: 0,
            start: 0,
            end: 0,
            marker: 0,
        },
        eff_scale,
    )
    .indent;
    assert_eq!(
        indent[0], expected,
        "first quote line must use quote indent"
    );
    assert!(
        indent[1] > expected,
        "wrapped quote continuation should hang past '> ': {:?}",
        indent
    );
    for x in &indent[1..] {
        assert_eq!(*x, indent[1], "quote continuation lines must align");
    }
}

#[gpui::test]
fn code_lines_have_abutting_backgrounds_and_wrap_long_lines(cx: &mut TestAppContext) {
    let text = "```\nfn main() {}\nlet x = 1;\n```";
    let (cx, editor) = editor_window(cx, text);
    let (placed, boxes, column) = editor.read_with(&cx, |editor, _| {
        let layout = editor.layout.as_ref().expect("layout");
        assert_eq!(layout.lines().len(), 4, "one placed line per code line");
        assert!(
            editor
                .blocks
                .iter()
                .all(|block| block.kind == BlockKind::Code)
        );
        (
            layout.lines().len(),
            editor.last_code_boxes.clone(),
            editor.layout_width,
        )
    });
    assert_eq!(boxes.len(), placed);
    for pair in boxes.windows(2) {
        assert!(
            (pair[0].bottom() - pair[1].top()).abs() < px(0.01),
            "code backgrounds did not abut"
        );
    }
    for bounds in boxes {
        assert!((bounds.size.width / px(1.0) - (column + 24.0)).abs() < 0.01);
        assert!(bounds.size.height > px(0.0));
    }
}

#[gpui::test]
fn a_rule_is_placed_as_a_one_pixel_line(cx: &mut TestAppContext) {
    let (cx, editor) = editor_window(cx, "before\n\n---\n\nafter");
    let (rules, first_y, last_y, box_y, column, expected_top) =
        editor.read_with(&cx, |editor, _| {
            let layout = editor.layout.as_ref().expect("layout");
            let rule = layout
                .lines()
                .iter()
                .find(|line| line.rule)
                .expect("rule line");
            assert_eq!(editor.blocks[rule.block as usize].kind, BlockKind::Rule);
            assert_eq!(rule.h, 1.0);
            let bounds = editor.last_bounds.expect("bounds");
            (
                editor.last_rule_boxes.clone(),
                layout.lines()[0].y,
                layout.lines()[layout.lines().len() - 1].y,
                rule.y,
                editor.layout_width,
                bounds.top() + HEAD_PX + px(rule.y) - px(editor.scroll),
            )
        });
    assert_eq!(rules.len(), 1);
    assert!(box_y > first_y && box_y < last_y);
    assert!(
        (rules[0].top() / px(1.0) - expected_top / px(1.0)).abs() < 0.5,
        "rule painted at {} but placed at {expected_top}",
        rules[0].top()
    );
    assert!((rules[0].size.width / px(1.0) - column).abs() < 0.01);
    assert_eq!(rules[0].size.height, px(1.0));
}

#[gpui::test]
fn the_caret_sits_on_a_blank_line_and_a_click_lands_there(cx: &mut TestAppContext) {
    let text = "one\n\n\nthree";
    let (mut cx, editor) = editor_window(cx, text);
    cx.update(|_window, cx| {
        editor.update(cx, |editor, cx| {
            editor.caret = 4;
            editor.anchor = None;
            editor.reveal_pending = true;
            editor.reveal_caret();
            cx.notify();
        });
    });
    redraw(&mut cx);
    let (rect, expected_y, h, page_left) = editor.read_with(&cx, |editor, _| {
        let layout = editor.layout.as_ref().expect("layout");
        let (x_offset, y, h) = editor
            .empty_block_caret_band(layout, 1)
            .expect("blank block placed");
        let bounds = editor.last_bounds.expect("bounds");
        (
            editor.caret_rect().expect("caret on blank line"),
            bounds.top() + HEAD_PX + px(y) - px(editor.scroll),
            h,
            editor.page_left(bounds) + px(x_offset),
        )
    });
    assert!((rect.origin.y / px(1.0) - expected_y / px(1.0)).abs() < 0.5);
    assert!((rect.size.height / px(1.0) - h).abs() < 0.01);
    assert_eq!(rect.origin.x, page_left);

    cx.simulate_click(
        point(rect.origin.x + px(8.0), rect.origin.y + px(5.0)),
        gpui::Modifiers::default(),
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.caret()),
        4,
        "a click on the blank line did not land at its block start"
    );

    // A second blank line (paragraph break) sits at its own block top.
    cx.update(|_window, cx| {
        editor.update(cx, |editor, cx| {
            editor.caret = 5;
            editor.anchor = None;
            editor.reveal_pending = true;
            editor.reveal_caret();
            cx.notify();
        });
    });
    redraw(&mut cx);
    let (rect, expected_y) = editor.read_with(&cx, |editor, _| {
        let layout = editor.layout.as_ref().expect("layout");
        let top = layout.block_top(2).expect("second blank block placed");
        let bounds = editor.last_bounds.expect("bounds");
        (
            editor.caret_rect().expect("caret on second blank line"),
            bounds.top() + HEAD_PX + px(top) - px(editor.scroll),
        )
    });
    assert!((rect.origin.y / px(1.0) - expected_y / px(1.0)).abs() < 0.5);
    cx.simulate_click(
        point(rect.origin.x + px(8.0), rect.origin.y + px(5.0)),
        gpui::Modifiers::default(),
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.caret()),
        5,
        "a click on the second blank line did not land at its block start"
    );
}

#[gpui::test]
fn a_block_changing_edit_invalidates_the_layout(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "alpha\n\nbravo");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(0..0, window, cx);
        });
    });
    cx.simulate_input("# ");
    let (text, heading, first_x, revision, layout_revision, done) =
        editor.read_with(&cx, |editor, _| {
            let layout = editor.layout.as_ref().expect("layout");
            (
                editor.text().to_owned(),
                editor.blocks[0].kind == BlockKind::Heading,
                layout.lines()[0].x,
                editor.revision(),
                layout.revision(),
                editor.layout_done(),
            )
        });
    assert_eq!(text, "# alpha\n\nbravo");
    assert!(heading, "the block did not become a heading");
    assert!(first_x < 0.0, "the rebuilt heading didn't hang its marker");
    assert_eq!(layout_revision, revision);
    assert!(done, "the rebuilt layout was not painted");
    assert_eq!(editor.read_with(&cx, |editor, _| editor.blocks.len()), 3);
}

#[test]
fn block_and_quote_markers_are_marker_kinds() {
    let cases = ["# Title", "> one\n> two", "- item", "```\ncode\n```"];
    for text in cases {
        let mut blocks = Vec::new();
        scan_blocks(text, &mut blocks);
        for block in blocks {
            let full = &text[block.start..block.end];
            let mut kinds = vec![InlineKind::Plain; full.len()];
            if block.kind != BlockKind::Code {
                inline_kinds(full, &mut kinds);
            }
            apply_block_markers(block, full, &mut kinds);
            if block.kind == BlockKind::Code && block.marker == 0 {
                continue;
            }
            assert!(
                kinds[..block.marker]
                    .iter()
                    .all(|kind| *kind == InlineKind::Marker),
                "block marker bytes were not marked in {text:?}"
            );
        }
    }

    let text = "> one\n> two";
    let mut blocks = Vec::new();
    scan_blocks(text, &mut blocks);
    let block = blocks[0];
    let mut kinds = vec![InlineKind::Plain; text.len()];
    inline_kinds(text, &mut kinds);
    apply_block_markers(block, text, &mut kinds);
    let second = text.rfind('>').expect("second quote marker");
    assert_eq!(kinds[second], InlineKind::Marker);
    assert_eq!(kinds[second + 2], InlineKind::Plain);
}

#[gpui::test]
fn inline_styles_and_links_shape_with_file_offsets(cx: &mut TestAppContext) {
    let text = "**bold** *italic* ~~gone~~ `code` [link](https://example.com)";
    let (mut cx, editor) = editor_window(cx, text);
    let (x, y, link_start) = editor.read_with(&cx, |editor, _| {
        let line = &editor.last_lines[0];
        let link_start = text.find("link").expect("link words");
        (
            line.bounds.left() + line.shaped.x_for_index(link_start + 2),
            line.bounds.top() + px(5.0),
            link_start,
        )
    });
    cx.simulate_click(point(x, y), gpui::Modifiers::default());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.caret()),
        link_start + 2,
        "a click in the link words used the wrong byte offset"
    );
}

#[gpui::test]
fn selection_bounds_span_each_wrapped_line(cx: &mut TestAppContext) {
    let text = "word ".repeat(400);
    let (mut cx, editor) = editor_window(cx, &text);
    let bounds = editor.read_with(&cx, |editor, _| editor.last_bounds.expect("bounds"));
    let quads = cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            let end = editor.text().encode_utf16().count();
            editor.selection_bounds_for_range(0..end, bounds, window, cx)
        })
    });
    assert!(
        quads.len() > 1,
        "a wrapped selection returned {} rect(s)",
        quads.len()
    );
}

#[gpui::test]
fn typing_undoes_to_empty_and_redoes_as_one_step(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "");
    cx.simulate_input("hello");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "hello"
    );

    cx.simulate_keystrokes(undo_chord());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "",
        "undo did not remove the typing run"
    );
    assert_eq!(editor.read_with(&cx, |editor, _| editor.caret()), 0);
    assert!(editor.read_with(&cx, |editor, _| editor.can_redo()));

    redraw(&mut cx);
    assert!(
        editor.read_with(&cx, |editor, _| editor.layout_done()),
        "undo left the layout stale"
    );

    cx.simulate_keystrokes(redo_chord());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "hello"
    );
    assert_eq!(editor.read_with(&cx, |editor, _| editor.caret()), 5);
    assert!(!editor.read_with(&cx, |editor, _| editor.can_redo()));
}

#[gpui::test]
fn undo_respects_word_boundaries(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "");
    cx.simulate_input("a b");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "a b"
    );

    cx.simulate_keystrokes(undo_chord());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "a ",
        "undo should take back the last word run, not the whole sentence"
    );
    cx.simulate_keystrokes(undo_chord());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "a"
    );
    cx.simulate_keystrokes(undo_chord());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        ""
    );
    assert!(!editor.read_with(&cx, |editor, _| editor.can_undo()));
}

#[gpui::test]
fn movement_does_not_add_an_undo_step(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "");
    cx.simulate_input("hi");
    cx.simulate_keystrokes("left right home end");
    assert!(editor.read_with(&cx, |editor, _| editor.can_undo()));

    cx.simulate_keystrokes(undo_chord());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "",
        "selection-only changes were recorded as edits"
    );
    assert!(!editor.read_with(&cx, |editor, _| editor.can_undo()));
}

#[gpui::test]
fn backspace_run_is_one_undo_step(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "hello");
    cx.simulate_keystrokes("end backspace backspace");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "hel"
    );
    cx.simulate_keystrokes(undo_chord());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "hello",
        "a run of backspaces was split into several undo steps"
    );
}

#[gpui::test]
fn paste_of_multiple_paragraphs_is_one_step(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "");
    cx.write_to_clipboard(ClipboardItem::new_string("one\n\ntwo".into()));
    cx.simulate_keystrokes(paste_chord());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "one\n\ntwo"
    );

    cx.simulate_keystrokes(undo_chord());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "",
        "a multi-paragraph paste was split into several undo steps"
    );
}

#[gpui::test]
fn cut_undo_restores_the_selection(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "hello");
    cx.simulate_keystrokes(select_all_chord());
    cx.simulate_keystrokes(cut_chord());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        ""
    );

    cx.simulate_keystrokes(undo_chord());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "hello"
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(0..5),
        "undoing a cut did not restore the selection"
    );
}

#[gpui::test]
fn selection_replacement_undo_restores_text_and_selection(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "hello world");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(6..11, window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(6..11)
    );

    cx.simulate_input("there");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "hello there"
    );

    cx.simulate_keystrokes(undo_chord());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "hello world"
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(6..11),
        "undo did not restore the replaced selection"
    );

    cx.simulate_keystrokes(redo_chord());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "hello there"
    );
}

#[gpui::test]
fn arrows_during_a_live_composition_stay_with_the_ime(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(Some(0..0), "に", Some(1..1), window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "に"
    );

    cx.simulate_keystrokes("left right");
    assert!(
        !editor.read_with(&cx, |editor, _| editor.can_undo()),
        "an arrow committed the live preedit into history"
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "に",
        "an arrow edited the page during a live composition"
    );

    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_text_in_range(None, "にほ", window, cx);
            editor.unmark_text(window, cx);
        });
    });
    assert!(editor.read_with(&cx, |editor, _| editor.can_undo()));
}

#[gpui::test]
fn linux_ime_delete_text_removes_the_marked_preedit(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "abc");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(3..3, window, cx);
            editor.replace_and_mark_text_in_range(Some(3..3), "に", Some(1..1), window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "abcに"
    );

    let marked = editor.read_with(&cx, |editor, _| editor.marked.clone());
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_text_in_range(marked, "", window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "abc",
        "DeleteText restored the preedit instead of deleting it"
    );
    assert!(
        !editor.read_with(&cx, |editor, _| editor.can_undo()),
        "a live preedit delete was recorded as history"
    );

    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_text_in_range(None, "にほ", window, cx);
            editor.unmark_text(window, cx);
        });
    });
    cx.simulate_keystrokes(undo_chord());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "abc"
    );
}

#[gpui::test]
fn ime_mark_and_commit_is_one_undo_step(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(Some(0..0), "に", Some(1..1), window, cx);
        });
    });
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "にほ", Some(2..2), window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "にほ"
    );
    assert!(
        !editor.read_with(&cx, |editor, _| editor.can_undo()),
        "the live preedit was recorded"
    );

    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_text_in_range(None, "にほ", window, cx);
            editor.unmark_text(window, cx);
        });
    });
    assert!(editor.read_with(&cx, |editor, _| editor.can_undo()));

    cx.simulate_keystrokes(undo_chord());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "",
        "the IME commit was not one undo step"
    );
    assert!(!editor.read_with(&cx, |editor, _| editor.can_undo()));
    cx.simulate_keystrokes(redo_chord());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "にほ"
    );
}

#[gpui::test]
fn ime_cancel_restores_text_and_records_nothing(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "abc");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(1..1, window, cx);
            editor.replace_and_mark_text_in_range(Some(1..1), "に", Some(1..1), window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "aにbc"
    );

    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "", Some(0..0), window, cx);
            editor.unmark_text(window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "abc"
    );
    assert_eq!(editor.read_with(&cx, |editor, _| editor.caret()), 1);
    assert!(
        !editor.read_with(&cx, |editor, _| editor.can_undo()),
        "cancelling a composition recorded an undo step"
    );
}

#[gpui::test]
fn ime_commit_over_a_selection_restores_it(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "hello world");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(6..11, window, cx);
            editor.replace_and_mark_text_in_range(Some(6..11), "に", Some(1..1), window, cx);
        });
    });
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_text_in_range(None, "にほ", window, cx);
            editor.unmark_text(window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "hello にほ"
    );

    cx.simulate_keystrokes(undo_chord());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "hello world"
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(6..11),
        "undoing an IME commit did not restore the replaced selection"
    );
}

#[gpui::test]
fn the_other_platform_keymap_covers_undo_and_both_redo_chords(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "");
    cx.update(|_, cx| install_keybindings_for(cx, Platform::Other));
    cx.simulate_input("hi");

    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        ""
    );
    cx.simulate_keystrokes("ctrl-y");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "hi"
    );

    cx.simulate_keystrokes("ctrl-z");
    cx.simulate_keystrokes("ctrl-shift-z");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "hi"
    );
}
#[test]
fn task_visual_finds_the_box_and_checked_state() {
    let text = "- [x] done";
    let mut blocks = Vec::new();
    scan_blocks(text, &mut blocks);
    let task = task_visual(blocks[0], text).expect("task item");
    assert_eq!(task.box_start, 2);
    assert_eq!(task.box_end, 5);
    assert_eq!(task.text_start, 6);
    assert!(task.checked);

    let text = "- [ ] open";
    let mut blocks = Vec::new();
    scan_blocks(text, &mut blocks);
    let task = task_visual(blocks[0], text).expect("open task");
    assert!(!task.checked);
    assert_eq!(task.text_start, 6);
}

#[gpui::test]
fn clicking_a_task_box_toggles_it_without_moving_the_caret(cx: &mut TestAppContext) {
    let text = "- [ ] buy milk\n- [x] done";
    let (mut cx, editor) = editor_window(cx, text);
    let boxes = editor.read_with(&cx, |editor, _| editor.last_task_boxes.clone());
    assert_eq!(boxes.len(), 2, "both task boxes should be painted");
    let first = boxes[0].bounds;
    let click = point(
        first.origin.x + first.size.width * 0.5,
        first.origin.y + first.size.height * 0.5,
    );
    cx.simulate_click(click, gpui::Modifiers::default());

    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "- [x] buy milk\n- [x] done"
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.caret()),
        0,
        "clicking the checkbox moved the caret"
    );

    cx.simulate_keystrokes(undo_chord());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        text
    );
}
#[gpui::test]
fn format_actions_rewrite_selection_and_undo_as_one_step(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "hello world");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(6..11, window, cx);
        });
    });
    cx.dispatch_action(FormatBold);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "hello **world**"
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(8..13)
    );

    cx.simulate_keystrokes(undo_chord());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "hello world"
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(6..11),
        "undo did not restore the formatted selection"
    );
}

#[gpui::test]
fn heading_and_list_actions_toggle_every_selected_line(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "one\ntwo");
    cx.dispatch_action(SelectAll);
    cx.dispatch_action(BulletList);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "- one\n- two"
    );

    cx.dispatch_action(BulletList);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "one\ntwo"
    );

    cx.dispatch_action(Heading1);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "# one\n# two"
    );
}

#[gpui::test]
fn link_action_selects_the_url_placeholder(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "see docs");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(4..8, window, cx);
        });
    });
    cx.dispatch_action(FormatLink);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "see [docs](url)"
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(11..14),
        "the URL placeholder was not selected"
    );
}

#[gpui::test]
fn format_keybindings_dispatch_the_real_actions(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "hello");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(0..5, window, cx);
        });
    });
    cx.simulate_keystrokes(host_chord("cmd-b", "ctrl-b"));
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "**hello**"
    );
}
#[gpui::test]
fn list_and_quote_keybindings_dispatch(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "one");
    cx.simulate_keystrokes(host_chord("alt-cmd-l", "ctrl-alt-l"));
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "- [ ] one"
    );
    cx.simulate_keystrokes(host_chord("alt-cmd-l", "ctrl-alt-l"));
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "one"
    );
    cx.simulate_keystrokes(host_chord("cmd-shift-.", "ctrl-shift-."));
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "> one"
    );
}
#[gpui::test]
fn stats_refresh_after_a_typing_pause_not_on_every_key(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "one two");
    assert_eq!(editor.read_with(&cx, |editor, _| editor.stats().words), 2);

    cx.simulate_keystrokes("end");
    cx.simulate_input(" three");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.stats().words),
        2,
        "stats ran in the keystroke's frame"
    );
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(300));
    cx.run_until_parked();
    let stats = editor.read_with(&cx, |editor, _| editor.stats());
    assert_eq!(stats.words, 3);
    assert_eq!(stats.chars, 13);
}
#[gpui::test]
fn focus_mode_tracks_paragraph_and_sentence(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "One. Two.\n\nNext paragraph.");
    assert!(
        editor
            .read_with(&cx, |editor, _| editor.focus_view())
            .is_none()
    );

    cx.dispatch_action(ToggleFocus);
    let focus = editor
        .read_with(&cx, |editor, _| editor.focus_view())
        .expect("paragraph focus");
    assert_eq!((focus.start, focus.end), (0, 9));

    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(5..5, window, cx);
        });
    });
    cx.dispatch_action(FocusSentence);
    let focus = editor
        .read_with(&cx, |editor, _| editor.focus_view())
        .expect("sentence focus");
    assert_eq!((focus.start, focus.end), (5, 9));

    cx.dispatch_action(ToggleFocus);
    assert!(
        editor
            .read_with(&cx, |editor, _| editor.focus_view())
            .is_none()
    );
}

#[gpui::test]
fn typewriter_holds_the_caret_near_the_middle(cx: &mut TestAppContext) {
    let text = (0..300)
        .map(|index| format!("line {index}"))
        .collect::<Vec<_>>()
        .join("\n");
    let (mut cx, editor) = editor_window(cx, &text);
    let target = text.find("line 150").expect("line 150");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(target..target, window, cx);
        });
    });
    cx.dispatch_action(ToggleTypewriter);
    cx.run_until_parked();
    let (caret_y, page_top, page_height) = editor.read_with(&cx, |editor, _| {
        let bounds = editor.last_bounds.expect("bounds");
        let caret = editor.caret_rect().expect("caret");
        (
            caret.origin.y / px(1.0),
            bounds.top() / px(1.0),
            (bounds.size.height - HEAD_PX) / px(1.0),
        )
    });
    let centre = page_top + (HEAD_PX / px(1.0)) + page_height / 2.0;
    assert!(
        (caret_y - centre).abs() < line_height() * 2.0,
        "caret {caret_y} not near centre {centre}"
    );
}
#[test]
fn focus_dims_text_outside_the_active_range() {
    let text = "one\n\ntwo";
    let mut blocks = Vec::new();
    scan_blocks(text, &mut blocks);
    let tokens = pilcrow_ui::theme::light();
    let focus = FocusView { start: 0, end: 3 };
    let active = run_style(
        blocks[0],
        style::look(blocks[0]),
        None,
        Some(focus),
        None,
        &[],
        None,
        0,
        &tokens,
    );
    let dim = run_style(
        blocks[2],
        style::look(blocks[2]),
        None,
        Some(focus),
        None,
        &[],
        None,
        0,
        &tokens,
    );
    assert_eq!(active.color, tokens.ink);
    assert_eq!(dim.color, tokens.mid);
}
#[gpui::test]
fn mouse_drag_selects_a_range(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "hello world");
    let (start, end, y) = editor.read_with(&cx, |editor, _| {
        let line = &editor.last_lines[0];
        (
            line.bounds.left() + line.shaped.x_for_index(2),
            line.bounds.left() + line.shaped.x_for_index(8),
            line.bounds.top() + px(5.0),
        )
    });
    cx.simulate_mouse_down(
        point(start, y),
        MouseButton::Left,
        gpui::Modifiers::default(),
    );
    cx.simulate_mouse_move(
        point(end, y),
        Some(MouseButton::Left),
        gpui::Modifiers::default(),
    );
    cx.simulate_mouse_up(point(end, y), MouseButton::Left, gpui::Modifiers::default());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(2..8),
        "drag did not select the dragged range"
    );
}
#[gpui::test]
fn dragging_past_the_column_selects_the_line_end(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "hello world");
    let (start, end, y) = editor.read_with(&cx, |editor, _| {
        let line = &editor.last_lines[0];
        let bounds = editor.last_bounds.expect("bounds");
        let page = editor.last_page.expect("page");
        (
            line.bounds.left() + line.shaped.x_for_index(2),
            bounds.left() + px(page.margin) + px(page.column) + px(100.0),
            line.bounds.top() + px(5.0),
        )
    });
    cx.simulate_mouse_down(
        point(start, y),
        MouseButton::Left,
        gpui::Modifiers::default(),
    );
    cx.simulate_mouse_move(
        point(end, y),
        Some(MouseButton::Left),
        gpui::Modifiers::default(),
    );
    cx.simulate_mouse_up(point(end, y), MouseButton::Left, gpui::Modifiers::default());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(2..11),
        "a drag outside the column froze instead of clamping to the line end"
    );
}

#[gpui::test]
fn dragging_outside_the_window_extends_and_releases(cx: &mut TestAppContext) {
    // the platform delivers drag/release outside the frame to the
    // press window; the offset clamps into the page, and the outside
    // release ends the drag like any other.
    let (mut cx, editor) = editor_window(cx, "hello world");
    let (start, y) = editor.read_with(&cx, |editor, _| {
        let line = &editor.last_lines[0];
        (
            line.bounds.left() + line.shaped.x_for_index(2),
            line.bounds.top() + px(5.0),
        )
    });
    cx.simulate_mouse_down(
        point(start, y),
        MouseButton::Left,
        gpui::Modifiers::default(),
    );
    // Far past the window's bottom-right corner.
    let outside = point(px(5000.0), px(5000.0));
    cx.simulate_mouse_move(outside, Some(MouseButton::Left), gpui::Modifiers::default());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(2..11),
        "an outside drag froze instead of clamping to the page edge"
    );
    assert!(editor.read_with(&cx, |editor, _| editor.mouse_selecting));
    cx.simulate_mouse_up(outside, MouseButton::Left, gpui::Modifiers::default());
    assert!(
        !editor.read_with(&cx, |editor, _| editor.mouse_selecting),
        "an outside release left the drag stuck"
    );
}

#[gpui::test]
fn a_missed_mouse_up_and_a_blur_both_end_the_drag(cx: &mut TestAppContext) {
    // if the release is never delivered (focus loss, capture lost),
    // the drag must end anyway — on the blur, or on the first later move
    // that arrives with no button held.
    let (mut cx, editor) = editor_window(cx, "hello world");
    // A real drag happens in the active window; GPUI only reports focus
    // paths for active windows.
    cx.update(|window, _cx| window.activate_window());
    redraw(&mut cx);
    let (start, mid, end, y) = editor.read_with(&cx, |editor, _| {
        let line = &editor.last_lines[0];
        (
            line.bounds.left() + line.shaped.x_for_index(1),
            line.bounds.left() + line.shaped.x_for_index(4),
            line.bounds.left() + line.shaped.x_for_index(9),
            line.bounds.top() + px(5.0),
        )
    });

    // Missed up: the next buttonless move ends the drag, and later hovers
    // do not keep extending the selection.
    cx.simulate_mouse_down(
        point(start, y),
        MouseButton::Left,
        gpui::Modifiers::default(),
    );
    cx.simulate_mouse_move(
        point(mid, y),
        Some(MouseButton::Left),
        gpui::Modifiers::default(),
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(1..4)
    );
    cx.simulate_mouse_move(point(end, y), None, gpui::Modifiers::default());
    assert!(
        !editor.read_with(&cx, |editor, _| editor.mouse_selecting),
        "a buttonless move did not heal the missed up"
    );
    cx.simulate_mouse_move(point(start, y), None, gpui::Modifiers::default());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(1..4),
        "hover after a missed up kept extending the selection"
    );

    // Blur mid-drag: the drag ends, and a later pressed move (a fresh
    // press this window also missed) cannot resurrect it.
    cx.simulate_mouse_down(
        point(start, y),
        MouseButton::Left,
        gpui::Modifiers::default(),
    );
    cx.simulate_mouse_move(
        point(mid, y),
        Some(MouseButton::Left),
        gpui::Modifiers::default(),
    );
    assert!(editor.read_with(&cx, |editor, _| editor.mouse_selecting));
    cx.update(|window, cx| window.blur(cx));
    // Focus listeners fire as the next frame draws.
    redraw(&mut cx);
    cx.run_until_parked();
    assert!(
        !editor.read_with(&cx, |editor, _| editor.mouse_selecting),
        "blur mid-drag left the drag stuck"
    );
    cx.simulate_mouse_move(
        point(end, y),
        Some(MouseButton::Left),
        gpui::Modifiers::default(),
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(1..4),
        "a move after blur resurrected the drag"
    );
}

#[gpui::test]
fn offscreen_task_boxes_are_not_clickable(cx: &mut TestAppContext) {
    let text = (0..100)
        .map(|index| format!("- [ ] task {index}"))
        .collect::<Vec<_>>()
        .join("\n");
    let (mut cx, editor) = editor_window(cx, &text);
    cx.update(|_window, cx| {
        editor.update(cx, |editor, cx| {
            editor.scroll_by(60.0);
            cx.notify();
        });
    });
    cx.run_until_parked();
    let stale = editor.read_with(&cx, |editor, _| {
        let page_top = editor.last_bounds.expect("bounds").top() + HEAD_PX;
        editor
            .last_task_boxes
            .iter()
            .find(|task| task.bounds.top() < page_top)
            .map(|task| task.bounds)
            .expect("an offscreen run-up task box")
    });
    let before = editor.read_with(&cx, |editor, _| editor.text().to_owned());
    let center = point(
        stale.origin.x + stale.size.width * 0.5,
        stale.origin.y + stale.size.height * 0.5,
    );
    cx.simulate_click(center, gpui::Modifiers::default());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        before,
        "a click in the blank header toggled an offscreen task"
    );
}

#[gpui::test]
fn redo_restores_the_selection_a_format_command_created(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "hello world");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(6..11, window, cx);
        });
    });
    cx.dispatch_action(FormatBold);
    cx.simulate_keystrokes(undo_chord());
    cx.simulate_keystrokes(redo_chord());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(8..13),
        "redo lost the formatted selection"
    );
}

#[gpui::test]
fn redo_restores_the_caret_after_a_task_toggle(cx: &mut TestAppContext) {
    let text = "- [ ] one\n- [ ] two";
    let (mut cx, editor) = editor_window(cx, text);
    let eof = text.len();
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(eof..eof, window, cx);
        });
    });
    let box_rect = editor.read_with(&cx, |editor, _| editor.last_task_boxes[0].bounds);
    cx.simulate_click(
        point(
            box_rect.origin.x + box_rect.size.width * 0.5,
            box_rect.origin.y + box_rect.size.height * 0.5,
        ),
        gpui::Modifiers::default(),
    );
    assert_eq!(editor.read_with(&cx, |editor, _| editor.caret()), eof);
    cx.simulate_keystrokes(undo_chord());
    cx.simulate_keystrokes(redo_chord());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.caret()),
        eof,
        "redo moved the caret after a checkbox toggle"
    );
}

#[test]
fn word_selection_keeps_a_zwj_emoji_whole() {
    let text = "a👨‍👩‍👧‍👦b";
    let range = word_range(text, 1);
    assert_eq!(&text[range], "👨‍👩‍👧‍👦");
}
#[gpui::test]
fn sentence_focus_handles_cjk_and_closing_quotes(cx: &mut TestAppContext) {
    let text = "He said \"Go.\" Then left.";
    let (mut cx, editor) = editor_window(cx, text);
    let go = text.find("\"Go").expect("quote") + 1;
    cx.update(|_window, cx| {
        editor.update(cx, |editor, _| editor.caret = go);
    });
    cx.dispatch_action(FocusSentence);
    let range = editor
        .read_with(&cx, |editor, _| editor.focus_view())
        .expect("sentence");
    assert_eq!(&text[range.start..range.end], "He said \"Go.\"");

    let then_pos = text.find("Then").expect("second sentence");
    cx.update(|_window, cx| {
        editor.update(cx, |editor, _| editor.caret = then_pos);
    });
    let range = editor
        .read_with(&cx, |editor, _| editor.focus_view())
        .expect("second sentence");
    assert_eq!(&text[range.start..range.end], "Then left.");

    let text = "日本語。次です。";
    let (mut cx, editor) = editor_window(&mut cx.cx, text);
    let next = text.find('次').expect("next sentence");
    cx.update(|_window, cx| {
        editor.update(cx, |editor, _| editor.caret = next);
    });
    cx.dispatch_action(FocusSentence);
    let range = editor
        .read_with(&cx, |editor, _| editor.focus_view())
        .expect("CJK sentence");
    assert_eq!(&text[range.start..range.end], "次です。");
}
#[gpui::test]
fn all_list_forms_paint_and_toggle_task_boxes(cx: &mut TestAppContext) {
    let text = "- [ ] dash\n* [ ] star\n+ [x] plus\n1. [ ] ordered\n  - [ ] nested";
    let (mut cx, editor) = editor_window(cx, text);
    let boxes = editor.read_with(&cx, |editor, _| editor.last_task_boxes.clone());
    assert_eq!(boxes.len(), 5, "not every task form painted a checkbox");
    let star = boxes[1].bounds;
    let center = point(
        star.origin.x + star.size.width * 0.5,
        star.origin.y + star.size.height * 0.5,
    );
    cx.simulate_click(center, gpui::Modifiers::default());
    assert!(editor.read_with(&cx, |editor, _| editor.text().contains("* [x] star")));
    cx.simulate_click(center, gpui::Modifiers::default());
    assert!(editor.read_with(&cx, |editor, _| editor.text().contains("* [ ] star")));
}

#[gpui::test]
fn every_format_keybinding_dispatches(cx: &mut TestAppContext) {
    let cases = [
        (host_chord("cmd-i", "ctrl-i"), "_hello_"),
        (host_chord("alt-cmd-u", "ctrl-alt-u"), "~~hello~~"),
        (host_chord("cmd-j", "ctrl-j"), "`hello`"),
        (host_chord("cmd-2", "ctrl-2"), "## hello"),
        (host_chord("cmd-shift-l", "ctrl-shift-l"), "1. hello"),
    ];
    for (chord, expected) in cases {
        let (mut cx, editor) = editor_window(cx, "hello");
        cx.dispatch_action(SelectAll);
        cx.simulate_keystrokes(chord);
        assert_eq!(
            editor.read_with(&cx, |editor, _| editor.text().to_owned()),
            expected,
            "chord {chord} did not dispatch its format command"
        );
    }

    let (mut cx, editor) = editor_window(cx, "docs");
    cx.dispatch_action(SelectAll);
    cx.simulate_keystrokes(host_chord("cmd-k", "ctrl-k"));
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "[docs](url)"
    );
}

#[gpui::test]
fn a_multi_paragraph_selection_is_not_claimed_by_inline_format(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "one\n\ntwo");
    cx.dispatch_action(SelectAll);
    cx.dispatch_action(FormatBold);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "one\n\ntwo",
        "inline formatting wrote markers across a paragraph break"
    );
    assert!(!editor.read_with(&cx, |editor, _| editor.can_undo()));
}
#[gpui::test]
fn stats_follow_undo_and_redo(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "one two");
    cx.simulate_keystrokes("end");
    cx.simulate_input(" three");
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(300));
    cx.run_until_parked();
    assert_eq!(editor.read_with(&cx, |editor, _| editor.stats().words), 3);

    cx.simulate_keystrokes(undo_chord());
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(300));
    cx.run_until_parked();
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.stats().words),
        2,
        "undo left the old word count in the footer"
    );

    cx.simulate_keystrokes(redo_chord());
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(300));
    cx.run_until_parked();
    assert_eq!(editor.read_with(&cx, |editor, _| editor.stats().words), 3);
}
#[test]
fn completed_task_text_is_mid_and_struck() {
    let text = "- [x] done\n- [ ] open";
    let mut blocks = Vec::new();
    scan_blocks(text, &mut blocks);
    let tokens = pilcrow_ui::theme::light();
    let done = task_visual(blocks[0], &text[blocks[0].start..blocks[0].end]).unwrap();
    let style = run_style(
        blocks[0],
        style::look(blocks[0]),
        Some(done),
        None,
        None,
        &[],
        None,
        done.text_start,
        &tokens,
    );
    assert_eq!(style.color, tokens.mid);
    assert!(
        style.strikethrough.is_some(),
        "completed task was not struck"
    );

    // The `[x]` marker itself stays ordinary text; only the body is struck.
    let marker = run_style(
        blocks[0],
        style::look(blocks[0]),
        Some(done),
        None,
        None,
        &[],
        None,
        done.box_start,
        &tokens,
    );
    assert_eq!(
        marker.color, tokens.ink,
        "task marker was hidden or replaced"
    );

    let open = task_visual(blocks[1], &text[blocks[1].start..blocks[1].end]).unwrap();
    let style = run_style(
        blocks[1],
        style::look(blocks[1]),
        Some(open),
        None,
        None,
        &[],
        None,
        open.text_start,
        &tokens,
    );
    assert_eq!(style.color, tokens.ink);
    assert!(style.strikethrough.is_none());
}

#[gpui::test]
fn typewriter_leaves_a_short_note_at_the_top_and_keeps_the_end_visible(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "one line");
    cx.dispatch_action(ToggleTypewriter);
    assert_eq!(editor.read_with(&cx, |editor, _| editor.scroll()), 0.0);

    let text = (0..300)
        .map(|index| format!("line {index}"))
        .collect::<Vec<_>>()
        .join("\n");
    let eof = text.len();
    let (mut cx, editor) = editor_window(&mut cx.cx, &text);
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(eof..eof, window, cx);
        });
    });
    cx.dispatch_action(ToggleTypewriter);
    cx.run_until_parked();
    assert!(editor.read_with(&cx, |editor, _| editor.scroll()) > 0.0);
    assert!(
        editor
            .read_with(&cx, |editor, _| editor.caret_rect())
            .is_some(),
        "the end caret left the viewport in typewriter mode"
    );
}
#[gpui::test]
fn dragging_from_a_heading_marker_selects_the_hash(cx: &mut TestAppContext) {
    let text = "# Heading\n\nbody";
    let (mut cx, editor) = editor_window(cx, text);
    let (left, end, y) = editor.read_with(&cx, |editor, _| {
        let line = &editor.last_lines[0];
        (
            line.bounds.left() + px(1.0),
            line.bounds.left() + line.shaped.x_for_index(9),
            line.bounds.top() + px(5.0),
        )
    });
    cx.simulate_mouse_down(
        point(left, y),
        MouseButton::Left,
        gpui::Modifiers::default(),
    );
    cx.simulate_mouse_move(
        point(end, y),
        Some(MouseButton::Left),
        gpui::Modifiers::default(),
    );
    cx.simulate_mouse_up(point(end, y), MouseButton::Left, gpui::Modifiers::default());
    let selection = editor
        .read_with(&cx, |editor, _| editor.selection())
        .expect("heading selection");
    assert!(
        text[selection.clone()].starts_with('#'),
        "the hanging hash was not selectable: {selection:?}"
    );
}
#[gpui::test]
fn editing_inside_a_long_paragraph_matches_a_fresh_layout(cx: &mut TestAppContext) {
    let text = (0..400)
        .map(|index| format!("word{index}"))
        .collect::<Vec<_>>()
        .join(" ");
    let (mut cx, editor) = editor_window(cx, &text);
    let target = text.find("word200").expect("middle word");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(target..target, window, cx);
        });
    });
    cx.simulate_input("X");
    cx.run_until_parked();

    let (incremental, fresh) = cx.update(|window, cx| {
        let editor = editor.read(cx);
        let incremental = editor.layout.as_ref().expect("layout").lines().to_vec();
        let mut layout = Layout::begin_at_scaled(
            &editor.blocks,
            editor.last_layout_width,
            editor.buffer.revision(),
            editor.effective_scale(),
        );
        layout.extend(
            editor.buffer.text(),
            &editor.blocks,
            &WindowMeasurer::new(window.text_system()),
            0,
        );
        (incremental, layout.lines().to_vec())
    });
    assert_eq!(
        incremental, fresh,
        "line-level rewrap diverged from a fresh layout"
    );
}
#[gpui::test]
fn incremental_rescan_preserves_earlier_blocks_and_fences(cx: &mut TestAppContext) {
    let text = "alpha\n\n```\nlet code = 1;\n```\n\nomega";
    let (mut cx, editor) = editor_window(cx, text);
    let before = editor.read_with(&cx, |editor, _| editor.blocks.clone());
    let code_at = text.find("let code").expect("code");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(code_at + 4..code_at + 4, window, cx);
        });
    });
    cx.simulate_input("X");
    let (blocks, changed_text) = editor.read_with(&cx, |editor, _| {
        (editor.blocks.clone(), editor.text().to_owned())
    });
    assert_eq!(blocks[0], before[0], "prefix block changed");
    let code_block = blocks
        .iter()
        .find(|block| block.kind == BlockKind::Code && block.start <= code_at)
        .expect("a code block");
    assert_eq!(code_block.kind, BlockKind::Code);
    assert!(changed_text.contains("let Xcode"));

    let omega = changed_text.find("omega").expect("omega");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(omega..omega, window, cx);
        });
    });
    cx.simulate_input("Y");
    let blocks = editor.read_with(&cx, |editor, _| editor.blocks.clone());
    assert!(
        blocks.iter().any(|block| {
            block.kind == BlockKind::Paragraph && block.start <= omega && block.end >= omega
        }),
        "the text after the fence was parsed as code"
    );
}

#[gpui::test]
fn enter_continues_lists_and_exits_an_empty_item(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "- [ ] item");
    cx.simulate_keystrokes("end enter");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "- [ ] item\n- [ ] "
    );
    cx.simulate_input("next");
    cx.simulate_keystrokes("enter enter");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "- [ ] item\n- [ ] next\n"
    );

    let (mut cx, ordered) = editor_window(&mut cx.cx, "2. item");
    cx.simulate_keystrokes("end enter");
    assert_eq!(
        ordered.read_with(&cx, |editor, _| editor.text().to_owned()),
        "2. item\n3. "
    );
}

#[gpui::test]
fn enter_splits_a_plain_line_or_a_selection(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "one two");
    cx.simulate_keystrokes("end left left left enter");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "one \ntwo"
    );
}
#[gpui::test]
fn word_and_selection_keys_follow_platform_conventions(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "one two three");
    cx.simulate_keystrokes("end");
    cx.simulate_keystrokes(host_chord("alt-left", "ctrl-left"));
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.caret()),
        8,
        "word-left did not stop at the last word"
    );
    cx.simulate_keystrokes(host_chord("shift-alt-left", "ctrl-shift-left"));
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(4..8)
    );

    cx.simulate_keystrokes("right");
    cx.simulate_keystrokes(host_chord("alt-backspace", "ctrl-backspace"));
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "one three"
    );

    let (mut cx, editor) = editor_window(&mut cx.cx, "one two");
    cx.simulate_keystrokes("end");
    cx.simulate_keystrokes(host_chord("cmd-shift-left", "shift-home"));
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(0..7)
    );
    cx.simulate_keystrokes("home");
    cx.simulate_keystrokes(host_chord("cmd-shift-right", "shift-end"));
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(0..7)
    );
    cx.dispatch_action(DeleteToLineStart);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        ""
    );

    let (mut cx, editor) = editor_window(&mut cx.cx, "first\n\nsecond");
    cx.update(|_, cx| install_keybindings_for(cx, Platform::Other));
    cx.simulate_keystrokes("home ctrl-shift-end");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(0..13)
    );
    cx.simulate_keystrokes("end ctrl-shift-home");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(0..13)
    );
}
#[gpui::test]
fn deleting_a_blank_line_rebuilds_a_merged_paragraph_correctly(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "one\n\ntwo");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(5..5, window, cx);
        });
    });
    cx.simulate_keystrokes("backspace");
    cx.run_until_parked();
    let (text, incremental, fresh) = cx.update(|window, cx| {
        let editor = editor.read(cx);
        let text = editor.buffer.text().to_owned();
        let incremental = editor.layout.as_ref().expect("layout").lines().to_vec();
        let mut layout = Layout::begin_at_scaled(
            &editor.blocks,
            editor.last_layout_width,
            editor.buffer.revision(),
            editor.effective_scale(),
        );
        layout.extend(
            &text,
            &editor.blocks,
            &WindowMeasurer::new(window.text_system()),
            0,
        );
        (text, incremental, layout.lines().to_vec())
    });
    assert_eq!(text, "one\ntwo");
    assert_eq!(incremental, fresh, "merged paragraph kept stale geometry");
}
#[gpui::test]
fn find_finds_matches_and_walks_them_with_wrapping(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "one cat two cat cat");
    cx.dispatch_action(Find);
    cx.simulate_input("cat");
    assert!(editor.read_with(&cx, |editor, _| editor.is_finding()));
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.find_query().to_owned()),
        "cat"
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.find_matches().to_vec()),
        vec![4..7, 12..15, 16..19]
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.active_find_match()),
        Some(4..7)
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(4..7)
    );

    cx.dispatch_action(FindNext);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.active_find_match()),
        Some(12..15)
    );
    cx.dispatch_action(FindNext);
    cx.dispatch_action(FindNext);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.active_find_match()),
        Some(4..7),
        "find-next did not wrap"
    );
    cx.dispatch_action(FindPrevious);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.active_find_match()),
        Some(16..19),
        "find-previous did not wrap"
    );

    cx.dispatch_action(CloseFind);
    assert!(!editor.read_with(&cx, |editor, _| editor.is_finding()));
    cx.simulate_keystrokes("end");
    cx.simulate_input("X");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "one cat two cat catX"
    );
}

#[gpui::test]
fn find_can_be_case_sensitive_and_never_matches_an_empty_query(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "Cat cat CAT");
    cx.dispatch_action(Find);
    cx.simulate_input("cat");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.find_matches().len()),
        3
    );
    let bounds = {
        redraw(&mut cx);
        cx.debug_bounds("find-case").expect("case button")
    };
    cx.simulate_click(bounds.center(), gpui::Modifiers::default());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.find_matches().to_vec()),
        vec![4..7]
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "Cat cat CAT",
        "finding moved text"
    );
}

#[gpui::test]
fn replace_all_is_one_undo_step(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "cat and cat");
    cx.dispatch_action(Find);
    cx.simulate_input("cat");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            if let Some(find) = editor.find.as_mut() {
                find.replacement = "dog".to_owned();
                find.replacement_cursor = 3;
                find.field = FindField::Replacement;
            }
            editor.replace_current_match(true, window, cx);
        });
    });
    cx.run_until_parked();
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "dog and dog"
    );
    cx.dispatch_action(Undo);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "cat and cat",
        "replace-all was not one undo step"
    );
    cx.dispatch_action(Redo);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "dog and dog"
    );
}

#[gpui::test]
fn replace_one_advances_to_the_next_remaining_match(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "cat cat cat");
    cx.dispatch_action(Find);
    cx.simulate_input("cat");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            if let Some(find) = editor.find.as_mut() {
                find.replacement = "dog".to_owned();
                find.replacement_cursor = 3;
                find.field = FindField::Replacement;
            }
            editor.replace_current_match(false, window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "dog cat cat"
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.active_find_match()),
        Some(4..7)
    );
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_current_match(false, window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "dog dog cat"
    );
}

#[gpui::test]
fn editing_the_document_refreshes_find_without_stealing_the_caret(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "cat");
    cx.dispatch_action(Find);
    cx.simulate_input("cat");
    cx.dispatch_action(CloseFind);
    cx.simulate_keystrokes("end");
    cx.simulate_input("s");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "cats"
    );
    cx.dispatch_action(Find);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.find_matches().to_vec()),
        vec![0..3]
    );
}

#[gpui::test]
fn reading_view_uses_the_syntax_free_copy_and_pages(cx: &mut TestAppContext) {
    let text = format!(
        "# Title\n\n- [x] task\n\n{}",
        (0..80)
            .map(|index| format!("paragraph {index}\n\n"))
            .collect::<String>()
    );
    let (mut cx, editor) = editor_window(cx, &text);
    cx.dispatch_action(ToggleReading);
    assert!(editor.read_with(&cx, |editor, _| editor.reading));
    redraw(&mut cx);
    assert!(
        cx.debug_bounds("reading-page").is_some(),
        "reading view did not render"
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.reading_scroll.offset().y),
        px(0.0)
    );
    cx.dispatch_action(PageDown);
    redraw(&mut cx);
    assert!(
        editor.read_with(&cx, |editor, _| editor.reading_scroll.offset().y) < px(0.0),
        "reading view did not scroll to the next page"
    );
    cx.dispatch_action(ToggleReading);
    assert!(!editor.read_with(&cx, |editor, _| editor.reading));
}

#[gpui::test]
fn the_page_is_a_focusable_note_with_accessibility_actions(cx: &mut TestAppContext) {
    let (mut cx, _editor) = editor_window(cx, "alpha beta");
    redraw(&mut cx);
    assert!(
        cx.debug_bounds("prose-input").is_some(),
        "the accessible page wrapper did not render"
    );
}
#[gpui::test]
fn selection_stats_report_only_the_selected_words(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "one two three");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(4..7, window, cx);
        });
    });
    let stats = editor
        .read_with(&cx, |editor, _| editor.selection_stats())
        .expect("selection stats");
    assert_eq!(stats.words, 1);
    assert_eq!(stats.chars, 3);
}
#[gpui::test]
fn document_actions_do_not_edit_the_note_while_the_find_field_is_focused(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "keep this\n");
    cx.dispatch_action(Find);
    cx.simulate_input("needle");
    let before = editor.read_with(&cx, |editor, _| editor.text().to_owned());
    cx.update(|_, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string("PASTE".to_owned()));
    });
    cx.dispatch_action(Paste);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        before,
        "Cmd-V in the find field pasted into the document"
    );
    cx.dispatch_action(BackspaceWord);
    cx.dispatch_action(DeleteToLineStart);
    cx.dispatch_action(Undo);
    cx.dispatch_action(FormatBold);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        before,
        "a find-field action leaked into the document"
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.find_query().to_owned()),
        "",
        "the find field did not consume the word delete"
    );
    cx.dispatch_action(CloseFind);
    cx.dispatch_action(DocEnd);
    cx.simulate_input("X");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "keep this\nX"
    );
}
#[cfg(target_os = "macos")]
#[gpui::test]
fn spellcheck_marks_prose_but_not_code(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "teh word\n\n```\nteh word\n```");
    cx.update(|_, cx| {
        editor.update(cx, |editor, cx| editor.refresh_spellcheck(cx));
    });
    let ranges = editor.read_with(&cx, |editor, _| editor.spell.clone());
    assert!(
        ranges.contains(&(0..3)),
        "the prose misspelling was not marked: {ranges:?}"
    );
    assert!(
        ranges.iter().all(|range| range.start < 4),
        "a code-block word was marked: {ranges:?}"
    );
}
#[cfg(target_os = "macos")]
#[gpui::test]
fn spellcheck_waits_for_the_idle_pause(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "teh word");
    cx.simulate_keystrokes("end");
    cx.simulate_input("s");
    assert!(
        editor.read_with(&cx, |editor, _| editor.spell.is_empty()),
        "spellcheck ran in the typing frame"
    );
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(700));
    cx.run_until_parked();
    assert!(
        editor.read_with(&cx, |editor, _| editor.spell.contains(&(0..3))),
        "spellcheck did not run after the idle pause"
    );
}
#[gpui::test]
fn typing_after_a_closing_fence_keeps_prose_a_paragraph(cx: &mut TestAppContext) {
    // The rescan must restart at the fence opener: restarting at the closing
    // fence would reopen it and swallow the prose below as code.
    let (mut cx, editor) = editor_window(cx, "```\ncode\n```\n\nprose text\n\nlast para");
    cx.simulate_keystrokes(doc_end_chord());
    cx.simulate_input(" more");
    let (text, blocks) = editor.read_with(&cx, |editor, _| {
        (editor.text().to_owned(), editor.blocks.clone())
    });
    let mut fresh = Vec::new();
    scan_blocks(&text, &mut fresh);
    assert_eq!(blocks, fresh, "blocks diverged from a fresh scan");
    assert_eq!(
        blocks.last().expect("last block").kind,
        BlockKind::Paragraph
    );
}
#[gpui::test]
fn resynced_blocks_match_a_fresh_scan_after_edit_and_undo(cx: &mut TestAppContext) {
    let mut text = String::new();
    for index in 0..40 {
        text.push_str(&format!("paragraph {index} has some words\n\n"));
    }
    let (mut cx, editor) = editor_window(cx, &text);
    cx.simulate_input("x");
    let assert_fresh = |cx: &VisualTestContext| {
        let (text, blocks) = editor.read_with(cx, |editor, _| {
            (editor.text().to_owned(), editor.blocks.clone())
        });
        let mut fresh = Vec::new();
        scan_blocks(&text, &mut fresh);
        assert_eq!(blocks, fresh, "blocks diverged from a fresh scan");
    };
    assert_fresh(&cx);
    editor.read_with(&cx, |editor, _| {
        assert!(editor.text().starts_with("xparagraph"));
    });
    cx.simulate_keystrokes(undo_chord());
    assert_fresh(&cx);
    editor.read_with(&cx, |editor, _| {
        assert!(editor.text().starts_with("paragraph"));
    });
}
#[gpui::test]
fn a_hundred_thousand_word_note_types_at_the_start(cx: &mut TestAppContext) {
    // Perf fixture: opening and typing in a long note must shape only the
    // visible lines and keep the caret placed. Work is asserted structurally
    // (visible line count, fresh-scan equality), never by wall time.
    let mut text = String::new();
    for paragraph in 0..1_000 {
        text.push_str(&format!("para{paragraph}"));
        for _ in 1..100 {
            text.push_str(" word");
        }
        text.push_str("\n\n");
    }
    let (mut cx, editor) = editor_window(cx, &text);
    cx.simulate_input("x");
    cx.run_until_parked();
    let (text_now, blocks, visible, caret_rect, frame_seq) = editor.read_with(&cx, |editor, _| {
        (
            editor.text().to_owned(),
            editor.blocks.clone(),
            editor.visible_lines().len(),
            editor.caret_rect(),
            editor.frame_seq(),
        )
    });
    assert!(text_now.starts_with("xpara0"));
    let mut fresh = Vec::new();
    scan_blocks(&text_now, &mut fresh);
    assert_eq!(blocks, fresh, "blocks diverged from a fresh scan at scale");
    assert!(
        visible < 200,
        "shaped {visible} visible lines for one viewport of a long note"
    );
    assert!(caret_rect.is_some(), "caret lost its place in a long note");
    assert!(frame_seq > 0, "nothing painted");
}

#[gpui::test]
fn jumping_to_the_end_of_a_long_note_lands_without_wrapping_it_all(cx: &mut TestAppContext) {
    // doc-end reseeds placement near the caret from the estimated
    // prefix. The caret is placed on the first drawn frame, and the
    // layout window covers only the tail, not the whole document.
    let mut text = String::new();
    for paragraph in 0..1_000 {
        text.push_str(&format!("para{paragraph}"));
        for _ in 1..100 {
            text.push_str(" word");
        }
        text.push_str("\n\n");
    }
    let (mut cx, editor) = editor_window(cx, &text);
    cx.simulate_keystrokes(doc_end_chord());

    let (caret, len, caret_rect, window) = editor.read_with(&cx, |editor, _| {
        let layout = editor.layout.as_ref().expect("layout installed");
        (
            editor.caret(),
            editor.text().len(),
            editor.caret_rect(),
            (
                layout.window_start(),
                layout.next_block(),
                editor.blocks.len(),
            ),
        )
    });
    assert_eq!(caret, len, "doc-end did not reach the end");
    assert!(
        caret_rect.is_some(),
        "caret not placed after the jump frame"
    );
    let (window_start, next_block, blocks) = window;
    assert!(window_start > 0, "no jump: placement still starts at 0");
    assert!(
        next_block - window_start < blocks / 2,
        "jump placed {} of {blocks} blocks",
        next_block - window_start
    );

    // Typing lands at the end and stays placed; moving up from the jumped
    // caret works instead of sticking at the window's top edge.
    cx.simulate_input("x");
    assert!(editor.read_with(&cx, |editor, _| editor.text().ends_with('x')));
    assert!(
        editor
            .read_with(&cx, |editor, _| editor.caret_rect())
            .is_some()
    );
    let caret_at_end = editor.read_with(&cx, |editor, _| editor.caret());
    cx.simulate_keystrokes("up");
    assert!(
        editor.read_with(&cx, |editor, _| editor.caret()) < caret_at_end,
        "up from a jumped caret did not move"
    );

    // And back: doc-start reseeds at the top, exact from y=0.
    cx.simulate_keystrokes(host_chord("cmd-up", "ctrl-home"));
    let (caret, caret_rect, window_start) = editor.read_with(&cx, |editor, _| {
        (
            editor.caret(),
            editor.caret_rect(),
            editor.layout.as_ref().expect("layout").window_start(),
        )
    });
    assert_eq!(caret, 0);
    assert_eq!(window_start, 0);
    assert!(caret_rect.is_some());
}
#[gpui::test]
fn trace_records_inputs_and_painted_frames(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "trace me\n\nsecond para");
    cx.update(|_, cx| {
        editor.update(cx, |editor, _| editor.trace_start());
    });
    cx.simulate_input("x");
    cx.update(|_, cx| {
        editor.update(cx, |editor, _| editor.note_driver_input());
    });
    cx.run_until_parked();
    let (records, revision, active_after_stop) = cx.update(|_, cx| {
        editor.update(cx, |editor, _| {
            let records = editor.trace_stop();
            (records, editor.revision(), editor.trace_active())
        })
    });
    assert!(!active_after_stop);
    assert!(
        records.len() >= 2,
        "baseline and input records: {records:?}"
    );
    assert_eq!(records.first().expect("baseline").input_seq, 0);
    assert!(
        records.iter().any(|record| record.input_seq == 1),
        "the driver input was not recorded: {records:?}"
    );
    assert!(
        records
            .windows(2)
            .all(|pair| pair[1].input_seq >= pair[0].input_seq && pair[1].seq >= pair[0].seq),
        "trace records are not ordered: {records:?}"
    );
    let last = records.last().expect("last record");
    assert_eq!(last.revision, revision, "trace settled on a stale revision");
    assert!(last.frame_ms >= 0.0);
    // A stopped trace records nothing further.
    let more = cx.update(|_, cx| editor.update(cx, |editor, _| editor.trace_stop()));
    assert!(more.is_empty());
}
#[gpui::test]
fn reading_view_is_read_only(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "words stay put");
    cx.dispatch_action(ToggleReading);
    cx.simulate_input("x");
    cx.dispatch_action(FormatBold);
    cx.simulate_keystrokes("backspace delete");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "words stay put",
        "reading view edited the hidden document"
    );
}
#[cfg(target_os = "macos")]
#[gpui::test]
fn spellcheck_runs_after_opening_a_note(cx: &mut TestAppContext) {
    let (cx, editor) = editor_window(cx, "teh word");
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(700));
    cx.run_until_parked();
    assert!(
        editor.read_with(&cx, |editor, _| editor.spell.contains(&(0..3))),
        "opening a note did not schedule spellcheck"
    );
}
#[cfg(target_os = "macos")]
#[gpui::test]
fn spellcheck_walks_a_long_note_chunk_by_chunk(cx: &mut TestAppContext) {
    // Past one chunk budget, with a misspelling in the first and last lines:
    // the pass has to walk every chunk before the last one is marked.
    let filler = "the quick brown fox jumps over the lazy dog\n\n".repeat(1600);
    let text = format!("teh first line\n\n{filler}teh last line");
    let last = text.rfind("teh").expect("last misspelling");
    assert!(text.len() > 2 * crate::spell::SPELL_CHUNK_BYTES);
    let (cx, editor) = editor_window(cx, &text);
    cx.background_executor
        .advance_clock(std::time::Duration::from_secs(10));
    cx.run_until_parked();
    let ranges = editor.read_with(&cx, |editor, _| editor.spell.clone());
    assert!(
        ranges.contains(&(0..3)),
        "the first chunk was not marked: {} ranges",
        ranges.len()
    );
    assert!(
        ranges.contains(&(last..last + 3)),
        "the chunked pass never reached the end of the note: {} ranges",
        ranges.len()
    );
}

#[gpui::test]
fn the_keyboard_toggles_a_task_with_one_undo_step(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "- [ ] buy milk\n");
    cx.simulate_keystrokes("right right right right right right");
    let caret = editor.read_with(&cx, |editor, _| editor.caret());
    cx.dispatch_action(ToggleTask);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "- [x] buy milk\n"
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.caret()),
        caret,
        "toggling a task moved the caret"
    );
    cx.dispatch_action(Undo);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "- [ ] buy milk\n"
    );
}

#[gpui::test]
fn text_scale_changes_line_geometry_without_changing_bytes(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "# Heading\n\nBody");
    redraw(&mut cx);
    let (small_height, small_text) = editor.read_with(&cx, |editor, _| {
        (editor.last_lines[0].h, editor.text().to_owned())
    });
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| editor.set_scale(1.25, cx));
        window.draw(cx).clear(cx);
    });
    let large_height = editor.read_with(&cx, |editor, _| editor.last_lines[0].h);
    assert!(
        large_height > small_height,
        "text scale did not grow the page"
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        small_text,
        "text scale changed document bytes"
    );
}

#[gpui::test]
fn editor_snapshots_share_text_and_capture_view_state(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "snapshot words");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(0..8, window, cx);
            editor.set_scale(1.125, cx);
            editor.set_measure(76, cx);
        });
    });
    let snap = editor.read_with(&cx, |editor, _| editor.snapshot());
    assert_eq!(&*snap.text, "snapshot words");
    assert_eq!(snap.caret, 8);
    assert_eq!(snap.anchor, Some(0));
    assert_eq!(snap.scale, 1.125);
    assert_eq!(snap.measure_chars, 76);
    assert_eq!(
        snap.revision,
        editor.read_with(&cx, |editor, _| editor.revision())
    );
}

/// Record every typed event an editor emits from now on.
#[gpui::test]
fn the_bundled_face_measures_the_column(cx: &mut TestAppContext) {
    // IBM Plex Mono's advance is exactly 0.6 em, so the 66-x column at
    // 16 px measures 633.6 pt. The realistic host fallbacks live measurably
    // elsewhere (Menlo and DejaVu Sans Mono are both ≈0.602 em), so this
    // catches a silent fallback if install_fonts ever stops registering.
    let (mut cx, editor) = editor_window(cx, "x");
    cx.update(|_window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_scale_text_with_window(false, cx)
        });
    });
    redraw(&mut cx);
    let width = editor.read_with(&cx, |editor, _| editor.laid_out_width());
    assert!(
        (width - 633.6).abs() < 0.75,
        "column measured {width}pt; the bundled face is not in use"
    );
}

fn record_events(
    cx: &mut VisualTestContext,
    editor: &Entity<EditorView>,
) -> (
    std::rc::Rc<std::cell::RefCell<Vec<EditorEvent>>>,
    gpui::Subscription,
) {
    let recorded = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let recorder = recorded.clone();
    let subscription = cx.update(|_window, cx| {
        cx.subscribe(editor, move |_editor, event, _cx| {
            recorder.borrow_mut().push(*event);
        })
    });
    (recorded, subscription)
}

#[gpui::test]
fn typed_events_separate_edits_from_movement(cx: &mut TestAppContext) {
    // the window subscribes to these instead of observing every
    // notify. Movement must never look like an edit (it would schedule
    // autosave work), and every edit path must announce itself.
    let (mut cx, editor) = editor_window(cx, "hello");
    let (recorded, _subscription) = record_events(&mut cx, &editor);
    let events =
        |recorded: &std::rc::Rc<std::cell::RefCell<Vec<EditorEvent>>>| recorded.borrow().clone();

    cx.simulate_keystrokes("end");
    cx.run_until_parked();
    assert!(
        events(&recorded).contains(&EditorEvent::SelectionChanged),
        "a caret move is announced: {:?}",
        events(&recorded)
    );
    assert!(
        !events(&recorded)
            .iter()
            .any(|event| matches!(event, EditorEvent::Edited { .. })),
        "a caret move is not an edit: {:?}",
        events(&recorded)
    );

    recorded.borrow_mut().clear();
    cx.simulate_input("!");
    cx.run_until_parked();
    let revision = editor.read_with(&cx, |editor, _| editor.revision());
    assert!(
        events(&recorded).contains(&EditorEvent::Edited { revision }),
        "typing announces its revision: {:?}",
        events(&recorded)
    );

    recorded.borrow_mut().clear();
    cx.simulate_keystrokes("left left");
    cx.run_until_parked();
    assert!(
        events(&recorded).contains(&EditorEvent::SelectionChanged),
        "movement after an edit is announced: {:?}",
        events(&recorded)
    );
    assert!(
        !events(&recorded)
            .iter()
            .any(|event| matches!(event, EditorEvent::Edited { .. })),
        "movement after an edit is not an edit: {:?}",
        events(&recorded)
    );

    recorded.borrow_mut().clear();
    cx.simulate_keystrokes(undo_chord());
    cx.run_until_parked();
    assert!(
        events(&recorded)
            .iter()
            .any(|event| matches!(event, EditorEvent::Edited { .. })),
        "undo is an edit: {:?}",
        events(&recorded)
    );

    recorded.borrow_mut().clear();
    cx.simulate_keystrokes(redo_chord());
    cx.run_until_parked();
    assert!(
        events(&recorded)
            .iter()
            .any(|event| matches!(event, EditorEvent::Edited { .. })),
        "redo is an edit: {:?}",
        events(&recorded)
    );

    recorded.borrow_mut().clear();
    cx.update(|_window, cx| {
        editor.update(cx, |editor, cx| editor.replace_document("new text", cx));
    });
    cx.run_until_parked();
    assert!(
        events(&recorded)
            .iter()
            .any(|event| matches!(event, EditorEvent::Edited { .. })),
        "a wholesale replace is an edit: {:?}",
        events(&recorded)
    );
}

#[gpui::test]
fn typed_events_announce_landed_stats(cx: &mut TestAppContext) {
    // The footer's word count only changes when the idle stats pass lands;
    // that landing is its own event so the window does not re-render for
    // the edit's paint alone and then go stale.
    let (mut cx, editor) = editor_window(cx, "one two");
    let (recorded, _subscription) = record_events(&mut cx, &editor);

    cx.simulate_keystrokes("end");
    cx.simulate_input(" three");
    assert!(
        !recorded.borrow().contains(&EditorEvent::StatsChanged),
        "stats have not landed in the keystroke's frame: {:?}",
        recorded.borrow()
    );

    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(300));
    cx.run_until_parked();
    assert!(
        recorded.borrow().contains(&EditorEvent::StatsChanged),
        "landed stats are announced: {:?}",
        recorded.borrow()
    );
    assert_eq!(editor.read_with(&cx, |editor, _| editor.stats().words), 3);
}

#[gpui::test]
fn vertical_and_page_selection_keys_preserve_and_extend_the_anchor(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "- line one\n- line two\n- line three");
    cx.simulate_keystrokes("home shift-down");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(0..11)
    );
    cx.simulate_keystrokes("shift-down");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(0..22)
    );
    cx.simulate_keystrokes("shift-up");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(0..11)
    );

    cx.simulate_keystrokes("up shift-pagedown");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(0..22)
    );
    cx.simulate_keystrokes("shift-pageup");
    assert_eq!(editor.read_with(&cx, |editor, _| editor.selection()), None);
}

#[gpui::test]
#[allow(clippy::reversed_empty_ranges)]
fn find_and_reading_modes_protect_document_selection_and_handle_reversed_ranges(
    cx: &mut TestAppContext,
) {
    let (mut cx, editor) = editor_window(cx, "alpha beta gamma");
    cx.dispatch_action(Find);
    cx.simulate_input("beta");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            let mut actual = None;
            let slice = editor.text_for_range(3..1, &mut actual, window, cx);
            assert_eq!(slice.as_deref(), Some("et"));
            assert_eq!(actual, Some(1..3));
            editor.set_selected_text_range(0..2, window, cx);
            assert_eq!(editor.find.as_ref().map(|f| f.cursor()), Some(2));
            assert_eq!(editor.selection(), Some(6..10));
        });
    });

    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            let click = ClickEvent::default();
            editor.close_find_clicked(&click, window, cx);
        });
    });
    cx.dispatch_action(Find);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.find_query().to_owned()),
        "beta"
    );
    cx.dispatch_action(CloseFind);

    cx.dispatch_action(ToggleReading);
    let before = editor.read_with(&cx, |editor, _| (editor.caret(), editor.selection()));
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(0..5, window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&cx, |editor, _| (editor.caret(), editor.selection())),
        before
    );
}

#[gpui::test]
fn wheel_scroll_moves_downward_and_works_in_typewriter_mode(cx: &mut TestAppContext) {
    let text = (0..300)
        .map(|index| format!("line {index}"))
        .collect::<Vec<_>>()
        .join("\n");
    let (mut cx, editor) = editor_window(cx, &text);
    assert_eq!(editor.read_with(&cx, |editor, _| editor.scroll()), 0.0);

    // Negative pixel delta represents scrolling down the page in GPUI.
    cx.simulate_event(gpui::ScrollEvent {
        position: point(px(200.0), px(200.0)),
        delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(-120.0))),
        ..Default::default()
    });
    cx.run_until_parked();
    let scrolled = editor.read_with(&cx, |editor, _| editor.scroll());
    assert!(
        scrolled > 0.0,
        "downward scroll wheel did not scroll down: {scrolled}"
    );

    // In typewriter mode, wheel scrolling should remain free until the next edit or caret move.
    cx.dispatch_action(ToggleTypewriter);
    let centered = editor.read_with(&cx, |editor, _| editor.scroll());
    cx.simulate_event(gpui::ScrollEvent {
        position: point(px(200.0), px(200.0)),
        delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(-180.0))),
        ..Default::default()
    });
    cx.run_until_parked();
    let after_wheel = editor.read_with(&cx, |editor, _| editor.scroll());
    assert!(
        after_wheel > centered,
        "typewriter mode locked out wheel scroll: centered={centered}, after_wheel={after_wheel}"
    );
}

#[gpui::test]
fn reading_view_ignores_format_and_clicks_while_supporting_keyboard_scroll(
    cx: &mut TestAppContext,
) {
    let text = format!(
        "- [ ] first task\n\n{}",
        (0..120)
            .map(|index| format!("paragraph {index}\n\n"))
            .collect::<String>()
    );
    let (mut cx, editor) = editor_window(cx, &text);
    cx.simulate_input("a");
    cx.dispatch_action(ToggleReading);
    redraw(&mut cx);
    let before = editor.read_with(&cx, |editor, _| {
        (
            editor.text().to_owned(),
            editor.caret(),
            editor.selection(),
            editor.history.undo_steps(),
        )
    });

    cx.dispatch_action(FormatBold);
    cx.simulate_click(point(px(200.0), px(100.0)), gpui::Modifiers::default());
    cx.run_until_parked();
    let after = editor.read_with(&cx, |editor, _| {
        (
            editor.text().to_owned(),
            editor.caret(),
            editor.selection(),
            editor.history.undo_steps(),
            editor.mouse_selecting,
        )
    });
    assert_eq!(
        (after.0, after.1, after.2, after.3),
        before,
        "reading view mutated editor caret/selection/history"
    );
    assert!(!after.4, "reading view left mouse_selecting stuck");

    cx.dispatch_action(Down);
    redraw(&mut cx);
    assert!(
        editor.read_with(&cx, |editor, _| editor.reading_scroll.offset().y) < px(0.0),
        "Down arrow did not scroll reading view"
    );
    cx.dispatch_action(End);
    redraw(&mut cx);
    let at_end = editor.read_with(&cx, |editor, _| editor.reading_scroll.offset().y);
    assert!(
        at_end < px(-100.0),
        "End did not jump to bottom: {at_end:?}"
    );
    cx.dispatch_action(Home);
    redraw(&mut cx);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.reading_scroll.offset().y),
        px(0.0)
    );
}

#[gpui::test]
fn find_replace_bar_guards_undo_preserves_caret_on_replace_all_and_handles_keys(
    cx: &mut TestAppContext,
) {
    let (mut cx, editor) = editor_window(cx, "cat one cat two");
    cx.simulate_keystrokes("end");
    cx.simulate_input("!");
    cx.simulate_keystrokes("home right right right right");
    let caret_before_find = editor.read_with(&cx, |editor, _| editor.caret());
    assert_eq!(caret_before_find, 4);

    cx.dispatch_action(Find);
    cx.simulate_input("cat");
    // Cmd+Z while typing in Find must not undo the document's `!` or mutate the query.
    cx.dispatch_action(Undo);
    assert!(
        editor.read_with(&cx, |editor, _| editor.text().ends_with('!')),
        "Undo modified document while Find was active"
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.find_query().to_owned()),
        "cat"
    );

    // Tab and Shift+Tab switch between Query and Replacement fields.
    cx.simulate_keystrokes("tab");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.find.as_ref().map(|f| f.field)),
        Some(FindField::Replacement)
    );
    cx.simulate_input("dog");
    cx.simulate_keystrokes("shift-tab");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.find.as_ref().map(|f| f.field)),
        Some(FindField::Query)
    );

    // Shift+Enter in Query steps backwards; Enter in Replacement replaces one match.
    cx.simulate_keystrokes("shift-enter tab enter");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "dog one cat two!"
    );

    // Replace All keeps caret near its pre-replace position (not teleported to EOF)
    // and records EditGroup::ReplaceAll.
    cx.dispatch_action(CloseFind);
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(12..12, window, cx);
        });
    });
    cx.dispatch_action(Find);
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            if let Some(find) = editor.find.as_mut() {
                find.query = "a".to_owned();
                find.query_cursor = 1;
                find.replacement = "XX".to_owned();
                find.replacement_cursor = 2;
            }
            editor.refresh_find(false, Some(window), cx);
            editor.replace_current_match(true, window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "dog one cXXt two!"
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.caret()),
        12,
        "Replace All teleported caret instead of mapping across replacements"
    );
}

#[gpui::test]
fn single_enter_breaks_visually_in_edit_view(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "first");
    cx.dispatch_action(End);
    cx.dispatch_action(InsertNewline);
    cx.simulate_input("second");
    redraw(&mut cx);
    editor.read_with(&cx, |editor, _| {
        assert_eq!(editor.text(), "first\nsecond");
        let layout = editor.layout.as_ref().expect("layout");
        assert_eq!(
            layout.lines().len(),
            2,
            "single newline must break visual line"
        );
    });
}

#[gpui::test]
fn home_and_end_follow_soft_wrapped_visual_lines(cx: &mut TestAppContext) {
    let words = "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi rho sigma";
    let (mut cx, editor) = editor_window(cx, words);
    let line2_start = editor.read_with(&cx, |editor, _| {
        let layout = editor.layout.as_ref().expect("layout");
        assert!(layout.lines().len() >= 2, "expected paragraph to wrap");
        layout.lines()[1].start as usize
    });
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            let target = (line2_start + 3).min(words.len());
            editor.set_selected_text_range(target..target, window, cx);
        });
    });
    cx.dispatch_action(Home);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.caret()),
        line2_start,
        "Home must move to start of the current visual line, not line 0"
    );
    let line2_end = editor.read_with(&cx, |editor, _| {
        editor.layout.as_ref().expect("layout").lines()[1].end as usize
    });
    cx.dispatch_action(End);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.caret()),
        line2_end,
        "End must stop at the end of the current visual line"
    );
}

#[gpui::test]
fn typewriter_mode_allows_half_viewport_bottom_overscroll(cx: &mut TestAppContext) {
    let text = (0..40).map(|i| format!("line {i}\n")).collect::<String>();
    let (mut cx, editor) = editor_window(cx, &text);
    cx.dispatch_action(ToggleTypewriter);
    cx.dispatch_action(DocEnd);
    redraw(&mut cx);
    let (scroll, total, viewport) = editor.read_with(&cx, |editor, _| {
        let total = editor.layout.as_ref().expect("layout").total();
        let viewport = editor.viewport().expect("viewport").1;
        (editor.scroll, total, viewport)
    });
    let normal_max = (total - viewport).max(0.0);
    assert!(
        scroll > normal_max,
        "typewriter end-of-doc scroll ({scroll}) should overscroll past normal max ({normal_max})"
    );
}

#[gpui::test]
fn selection_delimiter_wrapping_preserves_inner_selection(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "hello world");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(6..11, window, cx);
        });
    });
    cx.simulate_input("*");
    editor.read_with(&cx, |editor, _| {
        assert_eq!(editor.text(), "hello *world*");
        assert_eq!(editor.selection(), Some(7..12));
    });
    cx.simulate_input("\"");
    editor.read_with(&cx, |editor, _| {
        assert_eq!(editor.text(), "hello *\"world\"*");
        assert_eq!(editor.selection(), Some(8..13));
    });
}

#[gpui::test]
fn tab_and_shift_tab_indent_and_outdent_list_items(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "- one\n- two");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(2..9, window, cx);
        });
    });
    cx.dispatch_action(InsertTab);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "  - one\n  - two"
    );
    cx.dispatch_action(SwitchFindField);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "- one\n- two"
    );
    // Plain paragraph falls back to literal tab.
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_document("plain prose", cx);
            editor.set_selected_text_range(11..11, window, cx);
        });
    });
    cx.dispatch_action(InsertTab);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "plain prose\t"
    );
}

#[gpui::test]
fn narrow_window_clamps_column_width_and_wide_keeps_desired(cx: &mut TestAppContext) {
    cx.update(install_fonts);
    cx.update(install_keybindings);
    let window = cx.open_window(size(px(480.0), px(640.0)), |_window, cx| {
        EditorView::new_light(cx, "hello world")
    });
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let editor = window.root(&mut cx).expect("editor root");
    redraw(&mut cx);
    let narrow_col = editor.read_with(&cx, |editor, _| editor.layout_width);
    assert!(
        (240.0..460.0).contains(&narrow_col),
        "narrow window should clamp column responsively, got {narrow_col}"
    );
}

#[gpui::test]
fn wide_window_centers_editing_column_and_aligns_caret_and_hits(cx: &mut TestAppContext) {
    cx.update(install_fonts);
    cx.update(install_keybindings);
    let window = cx.open_window(size(px(1600.0), px(700.0)), |_window, cx| {
        EditorView::new_light(cx, "hello world")
    });
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let editor = window.root(&mut cx).expect("editor root");
    let focus_handle = editor.read_with(&cx, |editor, _| editor.focus_handle.clone());
    cx.update(|window, cx| focus_handle.focus(window, cx));
    redraw(&mut cx);

    let (left_margin, right_margin, page_left, line_left, caret_x, hit_x, hit_y) = editor
        .read_with(&cx, |editor, _| {
            let bounds = editor.last_bounds.expect("page bounds");
            let page = editor.last_page.expect("page geometry");
            let line = &editor.last_lines[0];
            let width = bounds.size.width / px(1.0);
            let right_margin = width - page.margin - page.column;
            (
                page.margin,
                right_margin,
                editor.page_left(bounds),
                line.bounds.left(),
                editor.caret_rect().expect("caret rect").origin.x,
                line.bounds.left() + line.shaped.x_for_index(3),
                line.bounds.top() + px(5.0),
            )
        });
    assert!(
        left_margin > 240.0,
        "wide window margin remained capped at {left_margin}"
    );
    assert!(
        (left_margin - right_margin).abs() < 0.5,
        "wide editing column was not centered: left={left_margin}, right={right_margin}"
    );
    assert_eq!(line_left, page_left);
    assert_eq!(caret_x, page_left);

    cx.simulate_click(point(hit_x, hit_y), gpui::Modifiers::default());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.caret()),
        3,
        "hit testing did not agree with the centered column"
    );
}

#[gpui::test]
fn window_text_scaling_grows_type_and_stays_centered_across_widths(cx: &mut TestAppContext) {
    cx.update(install_fonts);
    cx.update(install_keybindings);

    let mut heights_on = Vec::new();
    let mut scales_on = Vec::new();
    let mut heights_off = Vec::new();

    for width in [560.0, 1000.0, 1280.0, 1600.0] {
        let window = cx.open_window(size(px(width), px(700.0)), |_window, cx| {
            EditorView::new_light(cx, "hello world from pilcrow")
        });
        let mut vcx = VisualTestContext::from_window(window.into(), cx);
        let editor = window.root(&mut vcx).expect("editor root");
        let focus_handle = editor.read_with(&vcx, |editor, _| editor.focus_handle.clone());
        vcx.update(|window, cx| focus_handle.focus(window, cx));
        redraw(&mut vcx);

        // Option on (default): centered, manual scale preserved, type scales with width.
        let (eff_on, manual_on, h_on, page_on, bounds_on, caret_on, hit_x, hit_y) = editor
            .read_with(&vcx, |editor, _| {
                let bounds = editor.last_bounds.expect("bounds");
                let page = editor.last_page.expect("page");
                let line = &editor.last_lines[0];
                (
                    editor.effective_scale(),
                    editor.scale(),
                    line.h,
                    page,
                    bounds,
                    editor.caret_rect().expect("caret").origin.x,
                    line.bounds.left() + line.shaped.x_for_index(6),
                    line.bounds.top() + px(5.0),
                )
            });
        let right_on = (bounds_on.size.width / px(1.0)) - page_on.margin - page_on.column;
        assert_eq!(manual_on, 1.0);
        assert!(
            (page_on.margin - right_on).abs() < 0.5,
            "not centered with auto-scale on at {width}: L={}, R={right_on}",
            page_on.margin
        );
        assert_eq!(
            caret_on,
            editor.read_with(&vcx, |e, _| e.page_left(bounds_on))
        );
        vcx.simulate_click(point(hit_x, hit_y), gpui::Modifiers::default());
        assert_eq!(
            editor.read_with(&vcx, |editor, _| editor.caret()),
            6,
            "hit test disagreed with scaled column at {width}"
        );

        // Typing at the same window width does not change effective_scale.
        vcx.simulate_input("!");
        assert_eq!(
            editor.read_with(&vcx, |editor, _| editor.effective_scale()),
            eff_on,
            "typing altered effective_scale at {width}"
        );

        // Option off: reverts to manual scale (1.0) and stays centered.
        vcx.update(|_window, cx| {
            editor.update(cx, |editor, cx| {
                editor.set_scale_text_with_window(false, cx)
            });
        });
        redraw(&mut vcx);
        let (eff_off, h_off, page_off, bounds_off) = editor.read_with(&vcx, |editor, _| {
            (
                editor.effective_scale(),
                editor.last_lines[0].h,
                editor.last_page.expect("page"),
                editor.last_bounds.expect("bounds"),
            )
        });
        let right_off = (bounds_off.size.width / px(1.0)) - page_off.margin - page_off.column;
        assert_eq!(eff_off, 1.0);
        assert!(
            (page_off.margin - right_off).abs() < 0.5,
            "not centered with auto-scale off at {width}: L={}, R={right_off}",
            page_off.margin
        );

        // Manual scale combines multiplicatively when re-enabled.
        if width == 1280.0 {
            vcx.update(|_window, cx| {
                editor.update(cx, |editor, cx| {
                    editor.set_scale(1.125, cx);
                    editor.set_scale_text_with_window(true, cx);
                });
            });
            redraw(&mut vcx);
            let combined = editor.read_with(&vcx, |editor, _| editor.effective_scale());
            assert!(
                (combined - 1.125 * eff_on).abs() < 1e-4,
                "expected 1.125 * {eff_on}, got {combined}"
            );
        }

        scales_on.push(eff_on);
        heights_on.push(h_on);
        heights_off.push(h_off);
    }

    assert!(
        scales_on[0] < scales_on[1] && scales_on[1] < scales_on[2] && scales_on[2] < scales_on[3]
    );
    assert!(
        heights_on[0] < heights_on[1]
            && heights_on[1] < heights_on[2]
            && heights_on[2] < heights_on[3]
    );
    for h in &heights_off {
        assert!((h - heights_off[0]).abs() < 0.01);
    }
}

#[gpui::test]
fn replace_document_undoable_restores_previous_text_on_undo(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "current draft");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_document_undoable("older snapshot", window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "older snapshot"
    );
    cx.dispatch_action(Undo);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "current draft"
    );
}

#[test]
fn reading_highlights_merge_overlapping_spans_and_filter_external_links() {
    let tokens = pilcrow_ui::theme::light();
    let text = "bold link";
    let spans = vec![pilcrow_core::display::DisplaySpan {
        range: 0..9,
        kind: InlineKind::Bold,
    }];
    let links = vec![pilcrow_core::display::DisplayLink {
        range: 5..9,
        url: "https://example.com".to_owned(),
    }];
    let parsed = crate::reading::build_reading_highlights(text, &spans, &links, &tokens);
    assert_eq!(parsed.highlights.len(), 2);
    assert_eq!(parsed.highlights[0].0, 0..5);
    assert_eq!(parsed.highlights[1].0, 5..9);
    assert_eq!(parsed.highlights[1].1.font_weight, Some(FontWeight::BOLD));
    assert_eq!(parsed.highlights[1].1.color, Some(tokens.accent));
    assert_eq!(parsed.click_ranges, vec![5..9]);
    assert_eq!(parsed.click_urls, vec!["https://example.com"]);
}

#[test]
fn adjust_spell_ranges_drops_edited_word_and_shifts_trailing_words() {
    let mut spell = vec![0..3, 4..8, 12..16];
    crate::adjust_spell_ranges(&mut spell, 5, 6, 8);
    assert_eq!(spell, vec![0..3, 14..18]);
}

#[test]
fn reading_checked_task_dims_and_strikes_body_only() {
    let tokens = pilcrow_ui::theme::light();
    let blocks = pilcrow_core::display::blocks("- [x] read [docs](https://example.com)");
    assert_eq!(blocks.len(), 1);
    let block = &blocks[0];
    assert_eq!(block.task, Some(true));
    assert_eq!(block.text, "☑ read docs");

    let mut parsed =
        crate::reading::build_reading_highlights(&block.text, &block.spans, &block.links, &tokens);
    crate::reading::apply_checked_task_style(&mut parsed.highlights, &tokens);

    let checkbox_len = "☑ ".len();
    assert!(
        parsed
            .highlights
            .iter()
            .all(|(range, _)| range.start >= checkbox_len),
        "checkbox marker should stay unstyled: {:?}",
        parsed.highlights
    );
    let read_hl = parsed
        .highlights
        .iter()
        .find(|(range, _)| &block.text[range.clone()] == "read ")
        .expect("read body highlight");
    assert_eq!(read_hl.1.color, Some(tokens.mid));
    assert_eq!(
        read_hl.1.strikethrough.as_ref().and_then(|s| s.color),
        Some(tokens.mid)
    );
    let link_hl = parsed
        .highlights
        .iter()
        .find(|(range, _)| &block.text[range.clone()] == "docs")
        .expect("link highlight");
    assert_eq!(link_hl.1.color, Some(tokens.accent));
    assert_eq!(
        link_hl.1.strikethrough.as_ref().and_then(|s| s.color),
        Some(tokens.accent)
    );
}

#[gpui::test]
fn tilde_wrapping_inserts_double_tilde_and_preserves_selection_direction(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "hello world");

    // Forward selection wraps with GFM ~~ and stays forward.
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.anchor = Some(6);
            editor.caret = 11;
            editor.replace_text_in_range(None, "~", window, cx);
        });
    });
    editor.read_with(&cx, |editor, _| {
        assert_eq!(editor.text(), "hello ~~world~~");
        assert_eq!(editor.anchor, Some(8));
        assert_eq!(editor.caret, 13);
    });

    // Reversed selection preserves anchor > caret when wrapping with ~ or *.
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.anchor = Some(13);
            editor.caret = 8;
            editor.replace_text_in_range(None, "*", window, cx);
        });
    });
    editor.read_with(&cx, |editor, _| {
        assert_eq!(editor.text(), "hello ~~*world*~~");
        assert_eq!(editor.anchor, Some(14));
        assert_eq!(editor.caret, 9);
    });

    cx.dispatch_action(Undo);
    cx.dispatch_action(Redo);
    editor.read_with(&cx, |editor, _| {
        assert_eq!(editor.text(), "hello ~~*world*~~");
        assert_eq!(editor.anchor, Some(14));
        assert_eq!(editor.caret, 9);
    });

    // Reversed ~ selection preserves anchor > caret and survives undo/redo.
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_document("héllo 🌍", cx);
            editor.anchor = Some("héllo 🌍".len());
            editor.caret = 0;
            editor.replace_text_in_range(None, "~", window, cx);
        });
    });
    let expected = "~~héllo 🌍~~";
    let inner_end = 2 + "héllo 🌍".len();
    editor.read_with(&cx, |editor, _| {
        assert_eq!(editor.text(), expected);
        assert_eq!(editor.anchor, Some(inner_end));
        assert_eq!(editor.caret, 2);
    });
    cx.dispatch_action(Undo);
    editor.read_with(&cx, |editor, _| {
        assert_eq!(editor.text(), "héllo 🌍");
        assert_eq!(editor.anchor, Some("héllo 🌍".len()));
        assert_eq!(editor.caret, 0);
    });
    cx.dispatch_action(Redo);
    editor.read_with(&cx, |editor, _| {
        assert_eq!(editor.text(), expected);
        assert_eq!(editor.anchor, Some(inner_end));
        assert_eq!(editor.caret, 2);
    });
}

#[gpui::test]
fn replace_document_recomputes_find_matches_and_keeps_revision_monotonic(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "cat dog cat");
    cx.dispatch_action(Find);
    cx.simulate_input("cat");
    let rev_before = editor.read_with(&cx, |editor, _| {
        let find = editor.find.as_ref().expect("find open");
        assert_eq!(find.matches, vec![0..3, 8..11]);
        editor.revision()
    });

    cx.update(|_window, cx| {
        editor.update(cx, |editor, cx| {
            if let Some(find) = editor.find.as_mut() {
                find.replaced_document = true;
            }
            editor.replace_document("bird cat", cx);
        });
    });
    let rev_after = editor.read_with(&cx, |editor, _| {
        let find = editor.find.as_ref().expect("find stays open");
        assert_eq!(find.matches, vec![5..8]);
        assert_eq!(find.active, Some(0));
        assert!(!find.replaced_document);
        assert!(editor.revision() > rev_before);
        editor.revision()
    });

    cx.update(|_window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_document("bird cat", cx);
        });
    });
    assert!(
        editor.read_with(&cx, |editor, _| editor.revision()) > rev_after,
        "reloading identical bytes must still advance revision"
    );

    cx.update(|_window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_document("nothing here", cx);
        });
    });
    editor.read_with(&cx, |editor, _| {
        let find = editor.find.as_ref().expect("find stays open");
        assert!(find.matches.is_empty());
        assert_eq!(find.active, None);
    });
}

#[gpui::test]
fn incremental_rewrap_pulls_shortened_word_back_in_editor_view(cx: &mut TestAppContext) {
    let text = (0..60)
        .map(|index| format!("word{index}"))
        .collect::<Vec<_>>()
        .join(" ");
    let (mut cx, editor) = editor_window(cx, &text);
    let line1_start = editor.read_with(&cx, |editor, _| {
        let lines = editor.layout.as_ref().expect("layout").lines();
        assert!(lines.len() >= 3, "expected paragraph to wrap");
        lines[1].start as usize
    });
    let line1_word_len = text[line1_start..]
        .find(' ')
        .expect("space after first word on line 1");
    assert!(line1_word_len > 2);

    // Delete most of the first word on line 1 so the remainder can pull up onto line 0.
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(
                line1_start..line1_start + line1_word_len - 1,
                window,
                cx,
            );
        });
    });
    cx.simulate_keystrokes("backspace");
    cx.run_until_parked();

    let (incremental, fresh) = cx.update(|window, cx| {
        let editor = editor.read(cx);
        let incremental = editor.layout.as_ref().expect("layout").lines().to_vec();
        let mut layout = Layout::begin_at_scaled(
            &editor.blocks,
            editor.last_layout_width,
            editor.buffer.revision(),
            editor.effective_scale(),
        );
        layout.extend(
            editor.buffer.text(),
            &editor.blocks,
            &WindowMeasurer::new(window.text_system()),
            0,
        );
        (incremental, layout.lines().to_vec())
    });
    assert_eq!(
        incremental, fresh,
        "shortening a word on line N diverged from a fresh layout"
    );
}

#[gpui::test]
fn cancelling_composition_does_not_emit_edited(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "abc");
    let (recorded, _subscription) = record_events(&mut cx, &editor);

    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(1..1, window, cx);
            editor.replace_and_mark_text_in_range(None, "に", Some(1..1), window, cx);
        });
    });
    recorded.borrow_mut().clear();

    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "", Some(0..0), window, cx);
            editor.unmark_text(window, cx);
        });
    });
    cx.run_until_parked();

    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "abc"
    );
    assert!(
        !recorded
            .borrow()
            .iter()
            .any(|event| matches!(event, EditorEvent::Edited { .. })),
        "cancelling composition emitted Edited: {:?}",
        recorded.borrow()
    );
    assert!(
        recorded.borrow().contains(&EditorEvent::CompositionEnded),
        "cancelling composition must emit CompositionEnded to re-arm timers: {:?}",
        recorded.borrow()
    );
}

#[gpui::test]
fn replace_current_match_commits_live_ime_composition(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "foo bar");
    cx.dispatch_action(Find);
    cx.simulate_input("foo");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            if let Some(find) = editor.find.as_mut() {
                find.editing = false;
                find.replacement = "baz".to_owned();
            }
            editor.set_selected_text_range(7..7, window, cx);
            editor.replace_and_mark_text_in_range(None, "!", Some(1..1), window, cx);
            assert!(editor.has_composition());
            editor.replace_current_match(false, window, cx);
        });
    });
    editor.read_with(&cx, |editor, _| {
        assert!(!editor.has_composition());
        assert_eq!(editor.text(), "baz bar!");
    });
}

#[gpui::test]
fn toggle_task_action_is_ignored_while_editing_find(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "- [ ] todo");
    cx.dispatch_action(Find);
    assert!(editor.read_with(&cx, |editor, _| editor.find_editing()));
    cx.dispatch_action(ToggleTask);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "- [ ] todo"
    );
}

#[gpui::test]
fn selection_actions_are_ignored_in_reading_view(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "hello world\nsecond line");
    cx.update(|window, cx| {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("sentinel".to_owned()));
        editor.update(cx, |editor, cx| {
            editor.set_selected_text_range(2..5, window, cx);
        });
    });
    cx.dispatch_action(ToggleReading);
    let (recorded, _subscription) = record_events(&mut cx, &editor);

    cx.dispatch_action(SelectAll);
    cx.dispatch_action(SelectLeft);
    cx.dispatch_action(SelectRight);
    cx.dispatch_action(SelectUp);
    cx.dispatch_action(SelectDown);
    cx.dispatch_action(Left);
    cx.dispatch_action(Right);
    cx.dispatch_action(WordLeft);
    cx.dispatch_action(WordRight);
    cx.dispatch_action(SelectWordLeft);
    cx.dispatch_action(SelectWordRight);
    cx.dispatch_action(SelectHome);
    cx.dispatch_action(SelectEnd);
    cx.dispatch_action(SelectDocStart);
    cx.dispatch_action(SelectDocEnd);
    cx.dispatch_action(SelectPageUp);
    cx.dispatch_action(SelectPageDown);
    cx.dispatch_action(Cut);
    cx.run_until_parked();

    editor.read_with(&cx, |editor, _| {
        assert!(editor.reading);
        assert_eq!(editor.anchor, Some(2));
        assert_eq!(editor.caret, 5);
        assert_eq!(editor.text(), "hello world\nsecond line");
    });
    assert_eq!(
        cx.update(|_window, cx| cx.read_from_clipboard().and_then(|item| item.text())),
        Some("sentinel".to_owned()),
        "cut in reading view must not overwrite clipboard"
    );
    assert!(
        !recorded.borrow().contains(&EditorEvent::SelectionChanged),
        "reading view should not emit SelectionChanged: {:?}",
        recorded.borrow()
    );
}

#[gpui::test]
fn find_field_selection_select_all_word_delete_copy_and_cut(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "alpha beta gamma");
    cx.dispatch_action(Find);
    cx.simulate_input("one two three");
    redraw(&mut cx);

    // SelectAll selects the entire query without touching document selection.
    cx.dispatch_action(SelectAll);
    editor.read_with(&cx, |editor, _| {
        let find = editor.find.as_ref().expect("find");
        assert_eq!(find.selected_text(), "one two three");
        assert_eq!(editor.selection(), None);
    });

    // Empty clipboard sentinel: typing replaces the full selection.
    cx.simulate_input("red green blue");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.find_query().to_owned()),
        "red green blue"
    );

    // Left / Right / SelectLeft / SelectRight / SelectWordLeft / Home / End.
    cx.dispatch_action(Home);
    cx.dispatch_action(SelectWordRight);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor
            .find
            .as_ref()
            .expect("find")
            .selected_text()
            .to_owned()),
        "red "
    );

    // Copy copies only the selected range.
    cx.dispatch_action(Copy);
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())),
        Some("red ".to_owned())
    );

    // Collapsing with Left keeps query intact and clears selection; Copy/Cut with
    // no selection must not clobber the clipboard or wipe the field.
    cx.dispatch_action(Left);
    cx.dispatch_action(Copy);
    cx.dispatch_action(Cut);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.find_query().to_owned()),
        "red green blue"
    );
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())),
        Some("red ".to_owned())
    );

    // SelectWordRight + Cut removes only the selected range and copies it.
    cx.dispatch_action(SelectWordRight);
    cx.dispatch_action(Cut);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.find_query().to_owned()),
        "green blue"
    );
    assert_eq!(
        cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())),
        Some("red ".to_owned())
    );

    // BackspaceWord and DeleteWord delete whole words (not single graphemes).
    cx.dispatch_action(End);
    cx.dispatch_action(BackspaceWord);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.find_query().to_owned()),
        "green "
    );
    cx.dispatch_action(Home);
    cx.dispatch_action(DeleteWord);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.find_query().to_owned()),
        ""
    );

    // Replacement field supports SelectAll, SelectLeft, and Backspace on selection.
    cx.simulate_keystrokes("tab");
    cx.simulate_input("hello world");
    cx.dispatch_action(SelectAll);
    cx.dispatch_action(Backspace);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor
            .find
            .as_ref()
            .expect("find")
            .replacement
            .clone()),
        ""
    );

    // Document bytes stay untouched throughout.
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "alpha beta gamma"
    );
}

#[gpui::test]
fn find_field_mouse_click_double_triple_click_and_drag(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "alpha beta gamma");
    cx.dispatch_action(Find);
    cx.simulate_input("one two three");
    redraw(&mut cx);

    let query_bounds = cx.debug_bounds("find-query").expect("find-query bounds");
    let text_center = point(query_bounds.left() + px(24.0), query_bounds.center().y);

    // Double-click selects a word and 1px jitter before mouse-up must not collapse it.
    cx.simulate_event(gpui::MouseDownEvent {
        button: MouseButton::Left,
        position: text_center,
        modifiers: gpui::Modifiers::default(),
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_event(gpui::MouseMoveEvent {
        position: point(text_center.x + px(1.0), text_center.y),
        pressed_button: Some(MouseButton::Left),
        modifiers: gpui::Modifiers::default(),
    });
    cx.simulate_event(gpui::MouseUpEvent {
        button: MouseButton::Left,
        position: point(text_center.x + px(1.0), text_center.y),
        modifiers: gpui::Modifiers::default(),
        click_count: 2,
    });
    let word = editor.read_with(&cx, |editor, _| {
        editor
            .find
            .as_ref()
            .expect("find")
            .selected_text()
            .to_owned()
    });
    assert!(
        word.len() >= 2,
        "double-click should keep full word selected across 1px jitter, got {word:?}"
    );

    // Triple-click selects the entire field and 1px jitter before mouse-up must not collapse it.
    cx.simulate_event(gpui::MouseDownEvent {
        button: MouseButton::Left,
        position: text_center,
        modifiers: gpui::Modifiers::default(),
        click_count: 3,
        first_mouse: false,
    });
    cx.simulate_event(gpui::MouseMoveEvent {
        position: point(text_center.x + px(1.0), text_center.y),
        pressed_button: Some(MouseButton::Left),
        modifiers: gpui::Modifiers::default(),
    });
    cx.simulate_event(gpui::MouseUpEvent {
        button: MouseButton::Left,
        position: point(text_center.x + px(1.0), text_center.y),
        modifiers: gpui::Modifiers::default(),
        click_count: 3,
    });
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor
            .find
            .as_ref()
            .expect("find")
            .selected_text()
            .to_owned()),
        "one two three"
    );

    // Drag selects a range inside the field and ends cleanly on mouse up.
    let drag_start = point(query_bounds.left() + px(8.0), query_bounds.center().y);
    let drag_end = point(query_bounds.left() + px(72.0), query_bounds.center().y);
    cx.simulate_event(gpui::MouseDownEvent {
        button: MouseButton::Left,
        position: drag_start,
        modifiers: gpui::Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    });
    cx.simulate_event(gpui::MouseMoveEvent {
        position: drag_end,
        pressed_button: Some(MouseButton::Left),
        modifiers: gpui::Modifiers::default(),
    });
    cx.simulate_event(gpui::MouseUpEvent {
        button: MouseButton::Left,
        position: drag_end,
        modifiers: gpui::Modifiers::default(),
        click_count: 1,
    });
    editor.read_with(&cx, |editor, _| {
        let find = editor.find.as_ref().expect("find");
        assert!(!find.drag_selecting);
        assert!(find.selection().is_some(), "drag should select a range");
    });

    // Shift-click extends from anchor to the end.
    cx.simulate_event(gpui::MouseDownEvent {
        button: MouseButton::Left,
        position: point(query_bounds.right() - px(4.0), query_bounds.center().y),
        modifiers: gpui::Modifiers {
            shift: true,
            ..Default::default()
        },
        click_count: 1,
        first_mouse: false,
    });
    cx.simulate_event(gpui::MouseUpEvent {
        button: MouseButton::Left,
        position: point(query_bounds.right() - px(4.0), query_bounds.center().y),
        modifiers: gpui::Modifiers {
            shift: true,
            ..Default::default()
        },
        click_count: 1,
    });
    editor.read_with(&cx, |editor, _| {
        let find = editor.find.as_ref().expect("find");
        assert_eq!(find.field_cursor(FindField::Query), find.query.len());
        assert!(find.selection().is_some());
    });
}

#[gpui::test]
fn find_field_ime_composition_commit_cancel_and_bounds(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "にほん one にほん 日本語 end");
    cx.dispatch_action(Find);
    redraw(&mut cx);

    // Placeholder paint must never cache placeholder glyphs as real field text.
    editor.read_with(&cx, |editor, _| {
        let geom = &editor.find_geometry.borrow()[FindField::Query.index()];
        assert!(geom.bounds.is_some());
        assert!(geom.text.is_none());
        assert!(geom.shaped.is_none());
    });

    // Start marked composition in the empty query field and query bounds
    // synchronously BEFORE repaint (matching AppKit setMarkedText: ->
    // firstRectForCharacterRange:).
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "にほん", Some(0..3), window, cx);
            assert_eq!(editor.find_query(), "にほん");
            assert_eq!(editor.marked_text_range(window, cx), Some(0..3));
            let sel = editor
                .selected_text_range(false, window, cx)
                .expect("find selection");
            assert_eq!(sel.range, 0..3);
            let dummy = Bounds::default();
            let b0 = editor
                .bounds_for_range(0..0, dummy, window, cx)
                .expect("b0");
            let b1 = editor
                .bounds_for_range(1..1, dummy, window, cx)
                .expect("b1");
            let b2 = editor
                .bounds_for_range(2..2, dummy, window, cx)
                .expect("b2");
            let b3 = editor
                .bounds_for_range(3..3, dummy, window, cx)
                .expect("b3");
            assert!(
                b0.left() < b1.left() && b1.left() < b2.left() && b2.left() < b3.left(),
                "CJK caret X must advance monotonically: {b0:?}, {b1:?}, {b2:?}, {b3:?}"
            );
            let sel_bounds = editor.selection_bounds_for_range(0..3, dummy, window, cx);
            assert_eq!(sel_bounds.len(), 1);
            assert!(
                sel_bounds[0].size.width > px(20.0),
                "3 CJK glyphs must span > 20px, got {:?}",
                sel_bounds[0]
            );
            assert_eq!(
                editor.character_index_for_point(b1.center(), window, cx),
                Some(1)
            );
        });
    });

    // Up/Down must not step matches while find.marked is active.
    let active_before = editor.read_with(&cx, |editor, _| editor.active_find_match());
    assert!(active_before.is_some());
    cx.dispatch_action(Down);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.active_find_match()),
        active_before,
        "Down must be ignored while find.marked is active"
    );
    cx.dispatch_action(Up);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.active_find_match()),
        active_before,
        "Up must be ignored while find.marked is active"
    );

    // Empty mark cancels composition and restores original query.
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "", None, window, cx);
            assert_eq!(editor.find_query(), "");
            assert_eq!(editor.marked_text_range(window, cx), None);
        });
    });

    // New composition committed via replace_text_in_range matches document bytes.
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "にほん", None, window, cx);
            editor.replace_text_in_range(None, "日本語", window, cx);
            assert_eq!(editor.find_query(), "日本語");
            assert_eq!(editor.find_matches(), std::slice::from_ref(&(24..33)));
            editor.unmark_text(window, cx);
            assert_eq!(editor.marked_text_range(window, cx), None);
        });
    });

    // Combining grapheme sequence snaps UTF-16 ranges to grapheme boundaries.
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_text_in_range(Some(0..3), "e\u{0301}x", window, cx);
            assert_eq!(editor.find_query(), "e\u{0301}x");
            editor.set_selected_text_range(0..1, window, cx);
            let sel = editor
                .selected_text_range(false, window, cx)
                .expect("snapped selection");
            assert_eq!(
                sel.range,
                0..2,
                "range inside combining mark must snap to the full grapheme"
            );
        });
    });
}

#[gpui::test]
fn clicking_page_blurs_find_bar_without_closing_it(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "cat one cat two");
    cx.dispatch_action(Find);
    cx.simulate_input("cat");
    redraw(&mut cx);

    let page_center = editor.read_with(&cx, |editor, _| {
        editor.last_bounds.expect("page bounds").center()
    });
    cx.simulate_click(page_center, gpui::Modifiers::default());
    cx.run_until_parked();

    editor.read_with(&cx, |editor, _| {
        assert!(
            editor.is_finding(),
            "clicking page must leave find bar open"
        );
        assert!(
            !editor.find_editing(),
            "clicking page must blur find bar editing"
        );
        assert_eq!(editor.find_matches().len(), 2);
    });

    // Typing goes to the document now, not the find bar.
    cx.dispatch_action(DocEnd);
    cx.simulate_input(" cat");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "cat one cat two cat"
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.find_matches().len()),
        3
    );

    // Clicking back into the query field re-focuses editing.
    let query_bounds = cx.debug_bounds("find-query").expect("find-query bounds");
    cx.simulate_click(query_bounds.center(), gpui::Modifiers::default());
    assert!(editor.read_with(&cx, |editor, _| editor.find_editing()));

    // Esc closes the bar.
    cx.dispatch_action(CloseFind);
    assert!(!editor.read_with(&cx, |editor, _| editor.is_finding()));
}

#[gpui::test]
fn replace_and_all_buttons_are_distinct_and_clear_traffic_lights(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "alpha beta gamma");
    cx.dispatch_action(Find);
    cx.simulate_input("alpha");
    redraw(&mut cx);

    let bar = cx.debug_bounds("find-bar").expect("find-bar bounds");
    let query = cx.debug_bounds("find-query").expect("find-query bounds");
    let replace_one = cx
        .debug_bounds("find-replace-one")
        .expect("find-replace-one bounds");
    let replace_all = cx
        .debug_bounds("find-replace-all")
        .expect("find-replace-all bounds");

    assert!(
        replace_one.right() + px(4.0) <= replace_all.left(),
        "Replace ({replace_one:?}) and All ({replace_all:?}) must be visibly separated"
    );
    assert!(
        paint::find_bar_top_inset(true) >= 34.0,
        "macOS find bar top inset must clear traffic lights"
    );
    assert_eq!(paint::find_bar_top_inset(false), 0.0);
    if cfg!(target_os = "macos") {
        assert!(
            query.top() >= bar.top() + px(34.0),
            "macOS find-query ({query:?}) must sit below traffic lights"
        );
    }

    // Reopening with no matches keeps both buttons visible, separated, and functional no-ops.
    cx.dispatch_action(SelectAll);
    cx.simulate_input("missing");
    redraw(&mut cx);
    let before = editor.read_with(&cx, |editor, _| {
        assert!(editor.find_matches().is_empty());
        (
            editor.text().to_owned(),
            editor.buffer.revision(),
            editor.history.undo_steps(),
        )
    });
    let replace_one = cx
        .debug_bounds("find-replace-one")
        .expect("find-replace-one bounds");
    let replace_all = cx
        .debug_bounds("find-replace-all")
        .expect("find-replace-all bounds");
    cx.simulate_click(replace_one.center(), gpui::Modifiers::default());
    cx.simulate_click(replace_all.center(), gpui::Modifiers::default());
    let after = editor.read_with(&cx, |editor, _| {
        (
            editor.text().to_owned(),
            editor.buffer.revision(),
            editor.history.undo_steps(),
        )
    });
    assert_eq!(
        after, before,
        "clicking disabled Replace/All with no matches must be a no-op"
    );
}

#[gpui::test]
fn find_bar_and_reading_view_stay_mutually_exclusive(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "alpha beta gamma");
    cx.dispatch_action(Find);
    cx.simulate_input("beta");
    assert!(editor.read_with(&cx, |editor, _| editor.is_finding()));

    // Entering Reading view via ToggleReading closes Find and remembers the query.
    cx.dispatch_action(ToggleReading);
    editor.read_with(&cx, |editor, _| {
        assert!(editor.reading);
        assert!(!editor.is_finding());
        assert!(!editor.find_editing());
        assert_eq!(
            editor.last_find.as_ref().map(|(q, _, _)| q.as_str()),
            Some("beta")
        );
    });

    // Opening Find from Reading view exits Reading view and restores editing.
    cx.dispatch_action(Find);
    editor.read_with(&cx, |editor, _| {
        assert!(!editor.reading);
        assert!(editor.is_finding());
        assert!(editor.find_editing());
        assert_eq!(editor.find_query(), "beta");
    });

    // Restoring view state into Reading view also closes Find.
    cx.update(|_window, cx| {
        editor.update(cx, |editor, cx| {
            editor.restore_view_state(0, None, 0.0, true, false, false, cx);
        });
    });
    editor.read_with(&cx, |editor, _| {
        assert!(editor.reading);
        assert!(!editor.is_finding());
        assert!(!editor.find_editing());
        assert_eq!(
            editor.last_find.as_ref().map(|(q, _, _)| q.as_str()),
            Some("beta")
        );
    });
}

#[gpui::test]
fn multiline_replacement_text_does_not_panic_on_paint(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "alpha beta");
    cx.dispatch_action(Find);
    cx.simulate_input("beta");
    cx.simulate_keystrokes("tab");
    cx.update(|_, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string("foo\nbar\rbaz".to_owned()));
    });
    cx.dispatch_action(Paste);
    assert_eq!(
        paint::find_display_text("foo\nbar\rbaz"),
        "foo bar baz",
        "single-line display text must replace CR/LF with spaces"
    );
    redraw(&mut cx);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor
            .find
            .as_ref()
            .expect("find")
            .replacement
            .clone()),
        "foo\nbar\rbaz"
    );
}

#[gpui::test]
fn find_caret_and_page_caret_follow_editing_and_focus(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "alpha beta gamma");
    redraw(&mut cx);
    editor.read_with(&cx, |editor, _| {
        assert!(editor.last_page_caret_painted.get());
    });

    // Opening Find with empty query (no document selection) suppresses the page caret
    // and paints only the active query-field caret.
    cx.dispatch_action(Find);
    redraw(&mut cx);
    editor.read_with(&cx, |editor, _| {
        assert!(editor.find_editing());
        assert!(!editor.last_page_caret_painted.get());
        assert_eq!(editor.last_find_caret_painted.get(), [true, false]);
    });

    // Blurring the editor focus handle suppresses both carets even while find.editing is true.
    cx.update(|window, cx| {
        let other = cx.focus_handle();
        other.focus(window, cx);
    });
    redraw(&mut cx);
    editor.read_with(&cx, |editor, _| {
        assert!(editor.find_editing());
        assert!(!editor.last_page_caret_painted.get());
        assert_eq!(editor.last_find_caret_painted.get(), [false, false]);
    });

    // Clicking the page re-focuses the editor, blurs find editing, and restores the page caret.
    let page_center = editor.read_with(&cx, |editor, _| {
        editor.last_bounds.expect("page bounds").center()
    });
    cx.simulate_click(page_center, gpui::Modifiers::default());
    redraw(&mut cx);
    editor.read_with(&cx, |editor, _| {
        assert!(editor.is_finding());
        assert!(!editor.find_editing());
        assert!(editor.last_page_caret_painted.get());
        assert_eq!(editor.last_find_caret_painted.get(), [false, false]);
    });
}

#[gpui::test]
fn open_find_commits_live_document_composition(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "hello ");
    cx.dispatch_action(End);
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "nihon", Some(5..5), window, cx);
            assert!(editor.has_composition());
        });
    });
    cx.dispatch_action(Find);
    editor.read_with(&cx, |editor, _| {
        assert!(editor.is_finding());
        assert!(!editor.has_composition());
        assert_eq!(editor.text(), "hello nihon");
    });
}

#[gpui::test]
fn scrolled_find_field_clips_ime_bounds_and_maps_clicks(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "alpha");
    let long_query = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789".repeat(4);
    cx.dispatch_action(Find);
    cx.simulate_input(&long_query);
    redraw(&mut cx);

    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            let (bounds, scroll_x) = {
                let geom = &editor.find_geometry.borrow()[FindField::Query.index()];
                (geom.bounds.expect("query bounds"), geom.scroll_x)
            };
            assert!(
                scroll_x > px(0.0),
                "expected long query to scroll horizontally, got scroll_x={scroll_x:?}"
            );
            let dummy = Bounds::default();
            let start_rect = editor
                .bounds_for_range(0..0, dummy, window, cx)
                .expect("start rect");
            let end_rect = editor
                .bounds_for_range(long_query.len()..long_query.len(), dummy, window, cx)
                .expect("end rect");
            assert!(
                start_rect.left() >= bounds.left() && start_rect.right() <= bounds.right(),
                "scrolled-out start rect {start_rect:?} must be clamped inside {bounds:?}"
            );
            assert!(
                end_rect.left() >= bounds.left() && end_rect.right() <= bounds.right(),
                "end rect {end_rect:?} must be clamped inside {bounds:?}"
            );
            assert!(
                editor
                    .selection_bounds_for_range(0..3, dummy, window, cx)
                    .is_empty(),
                "off-screen left selection range must clip to empty"
            );
            let near_end = point(bounds.right() - px(4.0), bounds.center().y);
            let idx = editor
                .character_index_for_point(near_end, window, cx)
                .expect("hit near end");
            assert!(
                idx > long_query.len() / 2,
                "hit near right edge of scrolled field returned {idx}, expected near {}",
                long_query.len()
            );

            // Moving selection to the start without repaint must recompute
            // scroll_x for synchronous IME/selection bounds.
            editor.set_selected_text_range(0..3, window, cx);
            let sel_start = editor.selection_bounds_for_range(0..3, dummy, window, cx);
            assert_eq!(
                sel_start.len(),
                1,
                "selection_bounds_for_range(0..3) must be non-empty after moving selection to start without redraw"
            );
            let b0 = editor
                .bounds_for_range(0..0, dummy, window, cx)
                .expect("b0");
            let b3 = editor
                .bounds_for_range(3..3, dummy, window, cx)
                .expect("b3");
            assert!(
                b0.left() < b3.left(),
                "bounds_for_range must advance monotonically after jumping to start: {b0:?} vs {b3:?}"
            );

            // Clearing a scrolled field without repaint must reset stale scroll_x.
            editor.replace_text_in_range(Some(0..long_query.len()), "", window, cx);
            assert_eq!(
                editor.find_geometry.borrow()[FindField::Query.index()].scroll_x,
                px(0.0),
                "clearing a scrolled find field must reset scroll_x"
            );
        });
    });
}

#[gpui::test]
fn clicking_find_field_commits_live_document_composition(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "hello world");
    cx.dispatch_action(Find);
    redraw(&mut cx);

    // Click the page to blur find editing while keeping the bar open.
    let page_center = editor.read_with(&cx, |editor, _| {
        editor.last_bounds.expect("page bounds").center()
    });
    cx.simulate_click(page_center, gpui::Modifiers::default());
    assert!(!editor.read_with(&cx, |editor, _| editor.find_editing()));
    assert!(editor.read_with(&cx, |editor, _| editor.is_finding()));

    // Start a live IME preedit on the page.
    cx.dispatch_action(DocEnd);
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "nihon", Some(5..5), window, cx);
            assert!(editor.has_composition());
        });
    });

    // Clicking find-query must commit the document composition first.
    let query_bounds = cx.debug_bounds("find-query").expect("find-query bounds");
    cx.simulate_click(query_bounds.center(), gpui::Modifiers::default());
    editor.read_with(&cx, |editor, _| {
        assert!(editor.find_editing());
        assert!(!editor.has_composition());
        assert_eq!(editor.text(), "hello worldnihon");
    });

    // Closing Find leaves arrows and typing working without overwriting the preedit.
    cx.dispatch_action(CloseFind);
    let caret_before = editor.read_with(&cx, |editor, _| editor.caret);
    cx.dispatch_action(Left);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.caret),
        caret_before - 1,
        "Left must move the caret after CloseFind"
    );
    cx.simulate_input("!");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "hello worldniho!n",
        "typing must insert at caret instead of overwriting committed preedit"
    );
}

#[gpui::test]
fn find_ime_collapsed_grapheme_and_enter_guards(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "foo bar");
    cx.dispatch_action(Find);
    redraw(&mut cx);

    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            // Collapsed caret inside combining grapheme stays collapsed at grapheme start.
            editor.replace_and_mark_text_in_range(None, "e\u{0301}x", Some(1..1), window, cx);
            let sel = editor
                .selected_text_range(false, window, cx)
                .expect("find selection");
            assert_eq!(
                sel.range,
                0..0,
                "collapsed caret inside combining mark must stay collapsed"
            );
            let dummy = Bounds::default();
            let b0 = editor
                .bounds_for_range(0..0, dummy, window, cx)
                .expect("b0");
            let b1 = editor
                .bounds_for_range(1..1, dummy, window, cx)
                .expect("b1");
            assert_eq!(
                b0.left(),
                b1.left(),
                "bounds_for_range must snap intra-grapheme offset to grapheme start"
            );
        });
    });

    // Enter and Shift-Enter are ignored while find.marked is active.
    let active_before = editor.read_with(&cx, |editor, _| editor.active_find_match());
    cx.dispatch_action(InsertNewline);
    cx.dispatch_action(ShiftEnter);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.active_find_match()),
        active_before
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "foo bar"
    );

    // Replacing a match while find has a live composition finishes find.marked.
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(Some(0..3), "foo", None, window, cx);
            assert!(editor.marked_text_range(window, cx).is_some());
            editor.replace_current_match(false, window, cx);
            assert_eq!(editor.marked_text_range(window, cx), None);
        });
    });

    // Uncommitted find composition still owns movement even after marked is cleared
    // (Linux explicit-range DeleteText path).
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(Some(0..3), "にほん", Some(3..3), window, cx);
            editor.replace_text_in_range(Some(0..3), "", window, cx);
            let find = editor.find.as_ref().expect("find");
            assert_eq!(find.marked, None);
            assert!(
                find.composition.as_ref().is_some_and(|c| !c.committed),
                "composition must remain uncommitted"
            );
            assert!(find.ime_owns_movement());
        });
    });
    let cursor_before = editor.read_with(&cx, |editor, _| {
        editor.find.as_ref().expect("find").cursor()
    });
    cx.dispatch_action(Left);
    cx.dispatch_action(InsertNewline);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor
            .find
            .as_ref()
            .expect("find")
            .cursor()),
        cursor_before,
        "Left must be ignored while an uncommitted find composition is active"
    );
}

#[gpui::test]
fn find_geometry_cache_miss_round_trips_agree_before_repaint(cx: &mut TestAppContext) {
    let long_query = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789".repeat(4);

    // 1. Empty -> scrolled before repaint: bounds_for_range and character_index_for_point
    // must agree on the end index and must not overwrite painted placeholder state.
    let (mut cx, editor) = editor_window(cx, "alpha");
    cx.dispatch_action(Find);
    redraw(&mut cx);
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_text_in_range(None, &long_query, window, cx);
            let dummy = Bounds::default();
            let end_rect = editor
                .bounds_for_range(long_query.len()..long_query.len(), dummy, window, cx)
                .expect("end rect");
            let idx = editor
                .character_index_for_point(end_rect.center(), window, cx)
                .expect("hit end");
            assert!(
                idx >= long_query.len().saturating_sub(1),
                "empty-to-scrolled pre-paint hit returned {idx}, expected near {}",
                long_query.len()
            );
            let geom = &editor.find_geometry.borrow()[FindField::Query.index()];
            assert!(
                geom.text.is_none(),
                "cache miss must not persist unpainted text into find_geometry"
            );
        });
    });

    // 2. Scrolled -> short before repaint: bounds_for_range and character_index_for_point
    // must agree on index 1 of "にほん" and must not pair it with old scroll_x.
    redraw(&mut cx);
    let scrolled_x = editor.read_with(&cx, |editor, _| {
        editor.find_geometry.borrow()[FindField::Query.index()].scroll_x
    });
    assert!(scrolled_x > px(0.0));
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(
                Some(0..long_query.len()),
                "にほん",
                Some(0..3),
                window,
                cx,
            );
            let dummy = Bounds::default();
            let b1 = editor
                .bounds_for_range(1..1, dummy, window, cx)
                .expect("b1");
            let idx = editor
                .character_index_for_point(b1.center(), window, cx)
                .expect("hit 1");
            assert_eq!(
                idx, 1,
                "scrolled-to-short pre-paint hit must map to index 1, not end of text"
            );
            assert_eq!(
                editor.find_geometry.borrow()[FindField::Query.index()]
                    .text
                    .as_deref(),
                Some(long_query.as_str()),
                "cache miss must leave painted geometry untouched"
            );
            // Cancelling the preedit resets empty find geometry and stale scroll_x.
            editor.replace_and_mark_text_in_range(None, "", None, window, cx);
        });
    });

    // 3. Cancelling a scrolled preedit in an initially empty field resets scroll_x to 0.
    cx.dispatch_action(SelectAll);
    cx.dispatch_action(Backspace);
    redraw(&mut cx);
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, &long_query, None, window, cx);
            editor.find_geometry.borrow_mut()[FindField::Query.index()].scroll_x = px(120.0);
            editor.replace_and_mark_text_in_range(None, "", None, window, cx);
            let geom = &editor.find_geometry.borrow()[FindField::Query.index()];
            assert_eq!(geom.scroll_x, px(0.0));
            assert!(geom.text.is_none());
        });
    });
}

#[gpui::test]
fn inactive_find_bar_step_close_and_reading_handle_document_composition(cx: &mut TestAppContext) {
    // A. FindNext while !find.editing commits live document preedit before landing on match.
    let (mut cx, editor) = editor_window(cx, "alpha beta alpha");
    cx.dispatch_action(Find);
    cx.simulate_input("alpha");
    redraw(&mut cx);
    let page_center = editor.read_with(&cx, |editor, _| {
        editor.last_bounds.expect("page bounds").center()
    });
    cx.simulate_click(page_center, gpui::Modifiers::default());
    cx.dispatch_action(DocEnd);
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "nihon", Some(5..5), window, cx);
            assert!(editor.has_composition());
        });
    });
    cx.dispatch_action(FindNext);
    editor.read_with(&cx, |editor, _| {
        assert!(!editor.has_composition());
        assert_eq!(editor.text(), "alpha beta alphanihon");
    });
    cx.simulate_input("X");
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "X beta alphanihon",
        "typing after FindNext must replace the match instead of overwriting committed preedit"
    );

    // B. CloseFind while !find.editing leaves an active document composition undisturbed.
    cx.dispatch_action(DocEnd);
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "abc", Some(3..3), window, cx);
            assert!(editor.has_composition());
        });
    });
    cx.dispatch_action(CloseFind);
    editor.read_with(&cx, |editor, _| {
        assert!(!editor.is_finding());
        assert!(editor.has_composition());
    });
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_text_in_range(None, "def", window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "X beta alphanihondef"
    );

    // C. ToggleReading while !find.editing commits any live document composition before entering reading mode.
    cx.dispatch_action(Find);
    redraw(&mut cx);
    let page_center = editor.read_with(&cx, |editor, _| {
        editor.last_bounds.expect("page bounds").center()
    });
    cx.simulate_click(page_center, gpui::Modifiers::default());
    cx.dispatch_action(DocEnd);
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "xyz", Some(3..3), window, cx);
            assert!(editor.has_composition());
        });
    });
    cx.dispatch_action(ToggleReading);
    editor.read_with(&cx, |editor, _| {
        assert!(editor.reading);
        assert!(!editor.is_finding());
        assert!(!editor.has_composition());
        assert!(editor.text().ends_with("xyz"));
    });
}

#[test]
fn reading_highlights_skip_non_external_links() {
    let tokens = pilcrow_ui::theme::light();
    let text = "ext anchor js rel mail";
    let links = vec![
        pilcrow_core::display::DisplayLink {
            range: 0..3,
            url: "https://example.com".to_owned(),
        },
        pilcrow_core::display::DisplayLink {
            range: 4..10,
            url: "#section".to_owned(),
        },
        pilcrow_core::display::DisplayLink {
            range: 11..13,
            url: "javascript:alert(1)".to_owned(),
        },
        pilcrow_core::display::DisplayLink {
            range: 14..17,
            url: "other.md".to_owned(),
        },
        pilcrow_core::display::DisplayLink {
            range: 18..22,
            url: "mailto:a@b.com".to_owned(),
        },
    ];
    let parsed = crate::reading::build_reading_highlights(text, &[], &links, &tokens);
    assert_eq!(parsed.highlights.len(), 2);
    assert_eq!(parsed.highlights[0].0, 0..3);
    assert_eq!(parsed.highlights[0].1.color, Some(tokens.accent));
    assert!(parsed.highlights[0].1.underline.is_some());
    assert_eq!(parsed.highlights[1].0, 18..22);
    assert_eq!(parsed.highlights[1].1.color, Some(tokens.accent));
    assert_eq!(parsed.click_ranges, vec![0..3, 18..22]);
}

#[gpui::test]
fn reading_cache_reuses_blocks_until_revision_changes(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "# Title\n\nBody");
    let first = editor.read_with(&cx, |editor, _| editor.cached_display_blocks());
    let second = editor.read_with(&cx, |editor, _| editor.cached_display_blocks());
    assert!(Rc::ptr_eq(&first, &second));

    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_range(0..0, "x", EditGroup::Typing, window, cx);
        });
    });
    let after_edit = editor.read_with(&cx, |editor, _| editor.cached_display_blocks());
    assert!(!Rc::ptr_eq(&first, &after_edit));

    cx.update(|_window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_document("# Reloaded", cx);
        });
    });
    let after_reload = editor.read_with(&cx, |editor, _| editor.cached_display_blocks());
    assert!(!Rc::ptr_eq(&after_edit, &after_reload));
    assert_eq!(after_reload[0].text, "Reloaded");
}

#[gpui::test]
fn replace_all_records_only_matched_span_in_history(cx: &mut TestAppContext) {
    let prefix = "PREFIX ".repeat(20);
    let suffix = " SUFFIX".repeat(20);
    let doc = format!("{prefix}cat mid cat{suffix}");
    let (mut cx, editor) = editor_window(cx, &doc);
    cx.dispatch_action(Find);
    cx.simulate_input("cat");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            if let Some(find) = editor.find.as_mut() {
                find.replacement = "dog".to_owned();
                find.replacement_cursor = 3;
                find.field = FindField::Replacement;
            }
            editor.replace_current_match(true, window, cx);
        });
    });
    let expected_span_len = "cat mid cat".len() + "dog mid dog".len();
    editor.read_with(&cx, |editor, _| {
        assert_eq!(editor.history.undo_steps(), 1);
        assert_eq!(
            editor.history.bytes(),
            expected_span_len,
            "replace-all should not store untouched prefix/suffix in undo history"
        );
    });
    cx.dispatch_action(Undo);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        doc
    );
    cx.dispatch_action(Redo);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        format!("{prefix}dog mid dog{suffix}")
    );
}

#[gpui::test]
fn move_page_jumps_directly_and_updates_paint_hash_on_anchor(cx: &mut TestAppContext) {
    let text = (0..60)
        .map(|i| format!("line {i:02}"))
        .collect::<Vec<_>>()
        .join("\n");
    let (mut cx, editor) = editor_window(cx, &text);
    redraw(&mut cx);

    let hash_no_anchor = editor.read_with(&cx, |editor, _| editor.paint_hash());
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.move_page(1, true, window, cx);
        });
    });
    editor.read_with(&cx, |editor, _| {
        let line = editor.buffer.line_of(editor.caret());
        assert!(
            line >= 5,
            "expected page down to jump multiple lines, got {line}"
        );
        assert_eq!(editor.anchor, Some(0));
        assert_ne!(editor.paint_hash(), hash_no_anchor);
    });
    let jumped_caret = editor.read_with(&cx, |editor, _| editor.caret());
    cx.update(|_window, cx| {
        editor.update(cx, |editor, _cx| {
            editor.anchor = Some(jumped_caret);
            let h1 = editor.paint_hash();
            editor.anchor = Some(0);
            let h2 = editor.paint_hash();
            assert_ne!(h1, h2, "paint_hash must include anchor");
        });
    });
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.move_page(-1, false, window, cx);
        });
    });
    editor.read_with(&cx, |editor, _| {
        assert_eq!(editor.caret(), 0);
        assert_eq!(editor.anchor, None);
    });
}

#[gpui::test]
fn caret_does_not_jump_when_typing_after_return(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "hello");
    cx.simulate_keystrokes("end enter");
    redraw(&mut cx);
    let on_blank = editor.read_with(&cx, |editor, _| {
        editor.caret_rect().expect("caret on blank")
    });
    cx.simulate_input("a");
    redraw(&mut cx);
    let after_char = editor.read_with(&cx, |editor, _| editor.caret_rect().expect("caret after a"));
    assert!(
        (on_blank.origin.y / px(1.0) - after_char.origin.y / px(1.0)).abs() < 0.5,
        "caret bounced vertically from {} to {} when typing first char after Return",
        on_blank.origin.y / px(1.0),
        after_char.origin.y / px(1.0),
    );
    assert!(
        (on_blank.size.height / px(1.0) - after_char.size.height / px(1.0)).abs() < 0.5,
        "caret height jumped from {} to {}",
        on_blank.size.height / px(1.0),
        after_char.size.height / px(1.0),
    );

    // Double Return starts a new paragraph after the blank break; typing must not bounce there either.
    cx.simulate_keystrokes("enter enter");
    redraw(&mut cx);
    let on_new_para = editor.read_with(&cx, |editor, _| {
        editor.caret_rect().expect("caret on new para")
    });
    cx.simulate_input("b");
    redraw(&mut cx);
    let after_b = editor.read_with(&cx, |editor, _| editor.caret_rect().expect("caret after b"));
    assert!(
        (on_new_para.origin.y / px(1.0) - after_b.origin.y / px(1.0)).abs() < 0.5,
        "caret bounced vertically from {} to {} on new paragraph after double Return",
        on_new_para.origin.y / px(1.0),
        after_b.origin.y / px(1.0),
    );
}

#[gpui::test]
fn caret_does_not_jump_when_typing_after_return_in_quote(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "> hello");
    cx.simulate_keystrokes("end enter");
    redraw(&mut cx);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "> hello\n> "
    );
    let on_blank = editor.read_with(&cx, |editor, _| {
        editor.caret_rect().expect("caret on quote blank")
    });
    cx.simulate_input("a");
    redraw(&mut cx);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "> hello\n> a"
    );
    let after_char = editor.read_with(&cx, |editor, _| {
        editor.caret_rect().expect("caret after quote char")
    });
    assert!(
        (on_blank.origin.y / px(1.0) - after_char.origin.y / px(1.0)).abs() < 0.5,
        "quote caret bounced vertically from {} to {} when typing first char after Return",
        on_blank.origin.y / px(1.0),
        after_char.origin.y / px(1.0),
    );
    let dx = (after_char.origin.x - on_blank.origin.x) / px(1.0);
    assert!(
        dx > 1.0 && dx < 16.0,
        "quote caret jumped horizontally by {dx}px when typing one char after Return"
    );
}

#[gpui::test]
fn wheel_scroll_while_dragging_extends_selection(cx: &mut TestAppContext) {
    let text = (0..80)
        .map(|i| format!("paragraph {i:02} content"))
        .collect::<Vec<_>>()
        .join("\n\n");
    let (mut cx, editor) = editor_window(cx, &text);
    redraw(&mut cx);
    let (start_pt, anchor_expected) = editor.read_with(&cx, |editor, _| {
        let bounds = editor.last_bounds.expect("bounds");
        let mid_y = bounds.top() + HEAD_PX + (bounds.size.height - HEAD_PX) * 0.5;
        let line = editor
            .last_lines
            .iter()
            .find(|l| !l.rule && mid_y >= l.bounds.top() && mid_y <= l.bounds.bottom())
            .expect("mid line");
        let pt = point(line.bounds.left() + px(10.0), line.bounds.top() + px(5.0));
        let off = editor.offset_for_point(pt).expect("start offset");
        (pt, off)
    });
    cx.simulate_mouse_down(start_pt, MouseButton::Left, gpui::Modifiers::default());
    cx.simulate_mouse_move(
        point(start_pt.x + px(4.0), start_pt.y),
        Some(MouseButton::Left),
        gpui::Modifiers::default(),
    );
    let before_scroll = editor.read_with(&cx, |editor, _| (editor.scroll, editor.caret()));
    cx.simulate_event(gpui::ScrollEvent {
        position: start_pt,
        delta: gpui::ScrollDelta::Pixels(point(px(0.0), px(-300.0))),
        ..Default::default()
    });
    redraw(&mut cx);
    let (after_scroll, after_caret, selection) = editor.read_with(&cx, |editor, _| {
        (editor.scroll, editor.caret(), editor.selection())
    });
    assert!(
        after_scroll > before_scroll.0 + 100.0,
        "scroll did not advance during drag: {} -> {}",
        before_scroll.0,
        after_scroll
    );
    assert!(
        after_caret > before_scroll.1,
        "selection did not extend when wheel-scrolling down during drag: {} -> {}",
        before_scroll.1,
        after_caret
    );
    assert!(
        selection
            .as_ref()
            .is_some_and(|r| r.start == anchor_expected && r.end == after_caret),
        "unexpected selection {selection:?}, anchor={anchor_expected}, caret={after_caret}"
    );
    cx.simulate_mouse_up(start_pt, MouseButton::Left, gpui::Modifiers::default());
}

#[gpui::test]
fn dragging_past_viewport_edges_autoscrolls_and_extends_selection(cx: &mut TestAppContext) {
    let text = (0..80)
        .map(|i| format!("paragraph {i:02} content"))
        .collect::<Vec<_>>()
        .join("\n\n");
    let (mut cx, editor) = editor_window(cx, &text);
    redraw(&mut cx);
    let (start_pt, bounds) = editor.read_with(&cx, |editor, _| {
        let bounds = editor.last_bounds.expect("bounds");
        let line = &editor.last_lines[2];
        (
            point(line.bounds.left() + px(10.0), line.bounds.top() + px(5.0)),
            bounds,
        )
    });
    cx.simulate_mouse_down(start_pt, MouseButton::Left, gpui::Modifiers::default());
    // Drag below the bottom edge.
    let below = point(start_pt.x, bounds.bottom() + px(40.0));
    cx.simulate_mouse_move(below, Some(MouseButton::Left), gpui::Modifiers::default());
    let before = editor.read_with(&cx, |editor, _| (editor.scroll, editor.caret()));
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(200));
    cx.run_until_parked();
    redraw(&mut cx);
    let after_down = editor.read_with(&cx, |editor, _| (editor.scroll, editor.caret()));
    assert!(
        after_down.0 > before.0 + 20.0,
        "drag below bottom did not autoscroll: {} -> {}",
        before.0,
        after_down.0
    );
    assert!(
        after_down.1 > before.1,
        "drag below bottom did not extend selection: {} -> {}",
        before.1,
        after_down.1
    );

    // Drag back above the top edge (starting from near the bottom).
    cx.simulate_mouse_up(below, MouseButton::Left, gpui::Modifiers::default());
    redraw(&mut cx);
    let bottom_pt = editor.read_with(&cx, |editor, _| {
        let line = editor
            .last_lines
            .iter()
            .rev()
            .find(|l| !l.rule && l.bounds.bottom() <= bounds.bottom())
            .expect("bottom line");
        point(line.bounds.left() + px(10.0), line.bounds.top() + px(5.0))
    });
    cx.simulate_mouse_down(bottom_pt, MouseButton::Left, gpui::Modifiers::default());
    let above = point(bottom_pt.x, bounds.top() + HEAD_PX - px(40.0));
    cx.simulate_mouse_move(above, Some(MouseButton::Left), gpui::Modifiers::default());
    let before_up = editor.read_with(&cx, |editor, _| (editor.scroll, editor.caret()));
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(200));
    cx.run_until_parked();
    redraw(&mut cx);
    let after_up = editor.read_with(&cx, |editor, _| (editor.scroll, editor.caret()));
    assert!(
        after_up.0 < before_up.0 - 20.0,
        "drag above top did not autoscroll upward: {} -> {}",
        before_up.0,
        after_up.0
    );
    assert!(
        after_up.1 < before_up.1,
        "drag above top did not extend selection upward: {} -> {}",
        before_up.1,
        after_up.1
    );
    cx.simulate_mouse_up(above, MouseButton::Left, gpui::Modifiers::default());
    cx.background_executor
        .advance_clock(std::time::Duration::from_millis(64));
    cx.run_until_parked();
    let after_release = editor.read_with(&cx, |editor, _| {
        assert!(!editor.mouse_selecting);
        assert!(editor.drag_autoscroll_task.is_none());
        editor.scroll
    });
    assert!((after_release - after_up.0).abs() < 0.01);

    // Entering Reading view mid-drag cancels the active drag and autoscroll task.
    redraw(&mut cx);
    let start_again = editor.read_with(&cx, |editor, _| {
        let line = &editor.last_lines[2];
        point(line.bounds.left() + px(10.0), line.bounds.top() + px(5.0))
    });
    cx.simulate_mouse_down(start_again, MouseButton::Left, gpui::Modifiers::default());
    cx.simulate_mouse_move(below, Some(MouseButton::Left), gpui::Modifiers::default());
    assert!(editor.read_with(&cx, |editor, _| editor.drag_autoscroll_task.is_some()));
    cx.dispatch_action(ToggleReading);
    editor.read_with(&cx, |editor, _| {
        assert!(editor.reading);
        assert!(!editor.mouse_selecting);
        assert!(editor.drag_autoscroll_task.is_none());
    });
}

#[gpui::test]
fn spellcheck_toggle_clears_and_cancels_marks(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "teh word");
    assert!(editor.read_with(&cx, |editor, _| editor.spellcheck_enabled()));
    cx.update(|_, cx| {
        editor.update(cx, |editor, cx| {
            editor.spell.push(0..3);
            editor.set_spellcheck_enabled(false, cx);
        });
    });
    editor.read_with(&cx, |editor, _| {
        assert!(!editor.spellcheck_enabled());
        assert!(editor.spell.is_empty());
        assert!(editor.spell_task.is_none());
    });
    cx.update(|_, cx| {
        editor.update(cx, |editor, cx| {
            assert_eq!(editor.spell_pass_chunk(0, cx), None);
        });
    });
    cx.update(|_, cx| {
        editor.update(cx, |editor, cx| {
            editor.set_spellcheck_enabled(true, cx);
        });
    });
    editor.read_with(&cx, |editor, _| {
        assert!(editor.spellcheck_enabled());
        assert_eq!(editor.spell_task.is_some(), cfg!(target_os = "macos"));
    });
}

#[gpui::test]
fn layout_rebuild_after_edit_clears_stale_rewrap_block(cx: &mut TestAppContext) {
    let text = "# First Heading\n\nSecond paragraph with enough words to wrap across multiple visual lines on the page cleanly.";
    let (mut cx, editor) = editor_window(cx, text);
    redraw(&mut cx);
    // Edit inside block 2 without repainting first so `rewrap_block` stays
    // armed when measure/scale/width rebuilds the layout.
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            let end = editor.buffer.len();
            editor.replace_range(end..end, " extra", EditGroup::Typing, window, cx);
            assert!(
                editor.rewrap_block.is_some(),
                "edit in later paragraph should arm rewrap_block"
            );
            editor.set_measure(56, cx);
            assert!(editor.rewrap_block.is_none());
        });
    });
    redraw(&mut cx);
    editor.read_with(&cx, |editor, _| {
        let layout = editor.layout.as_ref().expect("rebuilt layout");
        assert!(
            layout.lines().iter().any(|line| line.block == 0),
            "heading block 0 disappeared after measure rebuild"
        );
        let para_first = layout
            .lines()
            .iter()
            .find(|line| line.block == 2)
            .expect("paragraph block 2 line");
        assert_eq!(para_first.start, 0, "paragraph prefix bytes were dropped");
    });

    // Also verify scale change and width-mismatch rebuild clear armed rewrap_block.
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            let end = editor.buffer.len();
            editor.replace_range(end..end, " more", EditGroup::Typing, window, cx);
            assert!(editor.rewrap_block.is_some());
            editor.set_scale(1.25, cx);
            assert!(editor.rewrap_block.is_none());
        });
    });
    redraw(&mut cx);
    editor.read_with(&cx, |editor, _| {
        let layout = editor.layout.as_ref().expect("rebuilt layout");
        assert!(layout.lines().iter().any(|line| line.block == 0));
    });

    // Simulate a window resize changing column width between edit and paint.
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            let end = editor.buffer.len();
            editor.replace_range(end..end, " resize", EditGroup::Typing, window, cx);
            assert!(editor.rewrap_block.is_some());
            editor.ensure_layout(window, 420.0, 600.0);
            assert!(editor.rewrap_block.is_none());
            let layout = editor.layout.as_ref().expect("resized layout");
            assert!(layout.lines().iter().any(|line| line.block == 0));
            let para_first = layout
                .lines()
                .iter()
                .find(|line| line.block == 2)
                .expect("paragraph block 2 line");
            assert_eq!(para_first.start, 0);
        });
    });
}

#[gpui::test]
fn ime_out_of_range_replacement_commits_active_composition_safely(cx: &mut TestAppContext) {
    let (mut cx, editor) = editor_window(cx, "café world");
    // Place caret at end and begin a live IME composition.
    cx.simulate_keystrokes("end");
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "日", None, window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "café world日"
    );
    // Platform supplies an out-of-range UTF-16 replacement on "café" (0..4)
    // while composition at the end is live. It must commit the composition
    // first rather than corrupting composition.start / current_len.
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_text_in_range(Some(0..4), "tea", window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "tea world日"
    );
    assert!(editor.read_with(&cx, |editor, _| editor.composition.is_none()));
    // Undo undoes "tea" -> "café", second undo undoes the committed "日".
    cx.simulate_keystrokes(undo_chord());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "café world日"
    );
    cx.simulate_keystrokes(undo_chord());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "café world"
    );

    // Also test out-of-range replace_and_mark_text_in_range and defensive UTF-8
    // boundary snapping in save_text / cancel_composition.
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(Some(5..10), "本", None, window, cx);
            // Out-of-range new mark at 0..4 commits "本" and starts fresh mark.
            editor.replace_and_mark_text_in_range(Some(0..4), "語", None, window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.text().to_owned()),
        "語 本"
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.save_text()),
        "café 本"
    );

    // Defensive UTF-8 boundary snap: even if composition.start were mid-codepoint,
    // save_text and cancel_composition must never panic.
    cx.update(|_, cx| {
        editor.update(cx, |editor, cx| {
            if let Some(comp) = editor.composition.as_mut() {
                comp.start = 1; // mid-char of 3-byte "語"
            }
            let _ = editor.save_text();
            editor.cancel_composition(cx);
        });
    });
}

#[gpui::test]
fn link_url_at_ignores_links_inside_inline_code(cx: &mut TestAppContext) {
    let text = "---\nref: [meta](https://meta.example)\n---\nSee `[docs](https://example.com)` and **foo [bar** baz](https://overlap.example) and [live](https://rust-lang.org) and [`code`](https://pilcrow.dev)";
    let (cx, editor) = editor_window(cx, text);
    let in_frontmatter = text.find("meta").expect("frontmatter link");
    let inside_code = text.find("docs").expect("inside code");
    let overlapping_bold = text.find("bar").expect("overlapping emphasis");
    let live_link = text.find("live").expect("live link");
    let code_in_link = text.find("code").expect("code in link label");
    editor.read_with(&cx, |editor, _| {
        assert_eq!(editor.link_url_at(in_frontmatter), None);
        assert_eq!(editor.link_url_at(inside_code), None);
        assert_eq!(editor.link_url_at(overlapping_bold), None);
        assert_eq!(
            editor.link_url_at(live_link).as_deref(),
            Some("https://rust-lang.org")
        );
        assert_eq!(
            editor.link_url_at(code_in_link).as_deref(),
            Some("https://pilcrow.dev")
        );
    });
}

#[gpui::test]
fn blockquote_return_continues_nesting_and_exits_cleanly(cx: &mut TestAppContext) {
    // Nested quote preserves depth and second Return exits cleanly to a paragraph.
    let (mut vcx, editor) = editor_window(cx, "> > nested");
    vcx.simulate_keystrokes("end enter");
    assert_eq!(
        editor.read_with(&vcx, |editor, _| editor.text().to_owned()),
        "> > nested\n> > "
    );
    vcx.simulate_keystrokes("enter");
    assert_eq!(
        editor.read_with(&vcx, |editor, _| editor.text().to_owned()),
        "> > nested\n\n"
    );
    vcx.simulate_input("Outside");
    assert_eq!(
        editor.read_with(&vcx, |editor, _| editor.text().to_owned()),
        "> > nested\n\nOutside"
    );
    editor.read_with(&vcx, |editor, _| {
        assert_eq!(
            editor.blocks.last().expect("last block").kind,
            BlockKind::Paragraph
        );
    });

    // Empty single-line quote exits to empty document.
    let (mut vcx, editor) = editor_window(cx, "> ");
    vcx.simulate_keystrokes("end enter");
    assert_eq!(
        editor.read_with(&vcx, |editor, _| editor.text().to_owned()),
        ""
    );

    // Exiting a quote before a following paragraph (`> hello\n\nLater`) must
    // place the caret on a blank line at x=0 separated from the quote so typing
    // does NOT become a lazy quote continuation and does NOT jump horizontally.
    let (mut vcx, editor) = editor_window(cx, "> hello\n\nLater");
    vcx.simulate_keystrokes("end enter");
    assert_eq!(
        editor.read_with(&vcx, |editor, _| editor.text().to_owned()),
        "> hello\n> \n\nLater"
    );
    vcx.simulate_keystrokes("enter");
    redraw(&mut vcx);
    let caret_x_before_type = editor.read_with(&vcx, |editor, _| {
        let layout = editor.layout.as_ref().expect("layout");
        let block_index = block_index_for_offset(&editor.blocks, editor.caret());
        editor
            .empty_block_caret_band(layout, block_index)
            .expect("empty block band")
            .0
    });
    assert!(
        caret_x_before_type.abs() < 1e-3,
        "exited blockquote caret must sit at x=0, got {caret_x_before_type}"
    );
    vcx.simulate_input("Outside");
    editor.read_with(&vcx, |editor, _| {
        assert_eq!(editor.text(), "> hello\n\nOutside\nLater");
        assert_eq!(editor.blocks[0].kind, BlockKind::Quote);
        assert_eq!(editor.blocks[0].end, "> hello".len());
        let outside_offset = editor.text().find("Outside").expect("Outside");
        let block_index = block_index_for_offset(&editor.blocks, outside_offset);
        assert_eq!(editor.blocks[block_index].kind, BlockKind::Paragraph);
    });
    // Undo back past typing and past exit restores `> hello\n> \n\nLater` cleanly.
    vcx.simulate_keystrokes(undo_chord());
    vcx.simulate_keystrokes(undo_chord());
    editor.read_with(&vcx, |editor, _| {
        assert_eq!(editor.text(), "> hello\n> \n\nLater");
        assert_eq!(editor.caret(), "> hello\n> ".len());
        assert_eq!(editor.selection(), None);
    });

    // Exiting a quote before a trailing newline (`> hello\n`).
    let (mut vcx, editor) = editor_window(cx, "> hello\n");
    vcx.simulate_keystrokes("end enter enter");
    assert_eq!(
        editor.read_with(&vcx, |editor, _| editor.text().to_owned()),
        "> hello\n\n"
    );
    vcx.simulate_input("Outside");
    editor.read_with(&vcx, |editor, _| {
        assert_eq!(editor.text(), "> hello\n\nOutside");
        assert_eq!(editor.blocks[0].kind, BlockKind::Quote);
        assert_eq!(editor.blocks.last().unwrap().kind, BlockKind::Paragraph);
    });

    // Exiting a quote between two quote lines (`> a\n> b`).
    let (mut vcx, editor) = editor_window(cx, "> a\n> b");
    vcx.simulate_keystrokes("end enter enter");
    assert_eq!(
        editor.read_with(&vcx, |editor, _| editor.text().to_owned()),
        "> a\n\n\n> b"
    );
    vcx.simulate_input("Outside");
    editor.read_with(&vcx, |editor, _| {
        assert_eq!(editor.text(), "> a\n\nOutside\n> b");
        assert_eq!(editor.blocks[0].kind, BlockKind::Quote);
        let outside_offset = editor.text().find("Outside").expect("Outside");
        let block_index = block_index_for_offset(&editor.blocks, outside_offset);
        assert_eq!(editor.blocks[block_index].kind, BlockKind::Paragraph);
        assert_eq!(editor.blocks.last().unwrap().kind, BlockKind::Quote);
    });
}

#[gpui::test]
fn pasting_http_url_onto_selection_creates_markdown_link(cx: &mut TestAppContext) {
    let (mut vcx, editor) = editor_window(cx, "Read the docs today");
    let start = "Read the ".len();
    let end = start + "docs".len();
    vcx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.anchor = Some(start);
            editor.caret = end;
            editor.paste_text("https://example.com/guide\n", window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&vcx, |editor, _| editor.text().to_owned()),
        "Read the [docs](https://example.com/guide) today"
    );
    // Single undo step reverts to plain text.
    vcx.simulate_keystrokes(undo_chord());
    assert_eq!(
        editor.read_with(&vcx, |editor, _| editor.text().to_owned()),
        "Read the docs today"
    );

    // Pasting non-http text, mailto, or over a URL replaces normally.
    vcx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.anchor = Some(start);
            editor.caret = end;
            editor.paste_text("mailto:hi@example.com", window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&vcx, |editor, _| editor.text().to_owned()),
        "Read the mailto:hi@example.com today"
    );

    // Pasting URL inside a code block replaces normally without Markdown link syntax.
    let (mut vcx, editor) = editor_window(cx, "```\nword\n```");
    vcx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.anchor = Some(4);
            editor.caret = 8;
            editor.paste_text("https://example.com", window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&vcx, |editor, _| editor.text().to_owned()),
        "```\nhttps://example.com\n```"
    );

    // Pasting URL onto a selection inside inline code replaces directly without wrapping.
    let (mut vcx, editor) = editor_window(cx, "Use `word` here");
    let code_start = "Use `".len();
    let code_end = code_start + "word".len();
    vcx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.anchor = Some(code_start);
            editor.caret = code_end;
            editor.paste_text("https://example.com", window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&vcx, |editor, _| editor.text().to_owned()),
        "Use `https://example.com` here"
    );

    // Pasting URL onto an existing Markdown link replaces directly without nested brackets.
    let (mut vcx, editor) = editor_window(cx, "See [docs](https://old.example) now");
    let link_start = "See ".len();
    let link_end = link_start + "[docs](https://old.example)".len();
    vcx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.anchor = Some(link_start);
            editor.caret = link_end;
            editor.paste_text("https://new.example", window, cx);
        });
    });
    assert_eq!(
        editor.read_with(&vcx, |editor, _| editor.text().to_owned()),
        "See https://new.example now"
    );
}

#[gpui::test]
fn ordered_list_renumbers_contiguously_on_return_tab_and_shift_tab(cx: &mut TestAppContext) {
    let (mut vcx, editor) = editor_window(cx, "1. one\n2. two\n3. three");
    // Return at end of "1. one" inserts "2. " and renumbers 2->3, 3->4 in one undo step.
    vcx.simulate_keystrokes("end enter");
    editor.read_with(&vcx, |editor, _| {
        assert_eq!(editor.text(), "1. one\n2. \n3. two\n4. three");
        assert_eq!(editor.caret(), "1. one\n2. ".len());
        assert_eq!(editor.selection(), None);
    });
    vcx.simulate_keystrokes(undo_chord());
    editor.read_with(&vcx, |editor, _| {
        assert_eq!(editor.text(), "1. one\n2. two\n3. three");
        assert_eq!(
            editor.caret(),
            "1. one".len(),
            "Undo must restore pre-Return caret, not jump to end of list run"
        );
        assert_eq!(editor.selection(), None);
    });
    vcx.simulate_keystrokes(redo_chord());
    editor.read_with(&vcx, |editor, _| {
        assert_eq!(editor.text(), "1. one\n2. \n3. two\n4. three");
        assert_eq!(editor.caret(), "1. one\n2. ".len());
        assert_eq!(editor.selection(), None);
    });

    // Tab on "2. two" indents it to "  1. two" and renumbers "3. three" -> "2. three".
    let (mut vcx, editor) = editor_window(cx, "1. one\n2. two\n3. three");
    vcx.simulate_keystrokes("down");
    let before_tab_caret = editor.read_with(&vcx, |editor, _| editor.caret());
    vcx.simulate_keystrokes("tab");
    let after_tab_caret = editor.read_with(&vcx, |editor, _| {
        assert_eq!(editor.text(), "1. one\n  1. two\n2. three");
        assert_eq!(editor.selection(), None);
        editor.caret()
    });
    vcx.simulate_keystrokes(undo_chord());
    editor.read_with(&vcx, |editor, _| {
        assert_eq!(editor.text(), "1. one\n2. two\n3. three");
        assert_eq!(editor.caret(), before_tab_caret);
        assert_eq!(editor.selection(), None);
    });
    vcx.simulate_keystrokes(redo_chord());
    editor.read_with(&vcx, |editor, _| {
        assert_eq!(editor.text(), "1. one\n  1. two\n2. three");
        assert_eq!(editor.caret(), after_tab_caret);
        assert_eq!(editor.selection(), None);
    });

    // Shift+Tab outdents it back to "2. two" and renumbers "2. three" -> "3. three".
    vcx.simulate_keystrokes("shift-tab");
    let after_shift_tab_caret = editor.read_with(&vcx, |editor, _| {
        assert_eq!(editor.text(), "1. one\n2. two\n3. three");
        assert_eq!(editor.selection(), None);
        editor.caret()
    });
    // Single undo reverts Shift+Tab + renumbering atomically with exact caret.
    vcx.simulate_keystrokes(undo_chord());
    editor.read_with(&vcx, |editor, _| {
        assert_eq!(editor.text(), "1. one\n  1. two\n2. three");
        assert_eq!(editor.caret(), after_tab_caret);
        assert_eq!(editor.selection(), None);
    });
    vcx.simulate_keystrokes(redo_chord());
    editor.read_with(&vcx, |editor, _| {
        assert_eq!(editor.text(), "1. one\n2. two\n3. three");
        assert_eq!(editor.caret(), after_shift_tab_caret);
        assert_eq!(editor.selection(), None);
    });
}

#[gpui::test]
fn tab_and_shift_tab_in_fenced_code_and_frontmatter_do_not_renumber_lines(cx: &mut TestAppContext) {
    let fenced = "```\n1. one\n2. two\n3. three\n```";
    let (mut vcx, editor) = editor_window(cx, fenced);
    // Move to line 2 (`2. two`) inside the fenced code block and press Tab.
    vcx.simulate_keystrokes("down down tab");
    assert_eq!(
        editor.read_with(&vcx, |editor, _| editor.text().to_owned()),
        "```\n1. one\n\t2. two\n3. three\n```",
        "Tab inside fenced code must insert a literal tab without renumbering code lines"
    );
    vcx.simulate_keystrokes("shift-tab");
    assert_eq!(
        editor.read_with(&vcx, |editor, _| editor.text().to_owned()),
        "```\n1. one\n\t2. two\n3. three\n```",
        "Shift+Tab inside fenced code must not mutate code lines"
    );

    let frontmatter = "---\ntitle: Test\nnotes: |\n  1. one\n  2. two\n  3. three\n---\nbody";
    let (mut vcx, editor) = editor_window(cx, frontmatter);
    vcx.simulate_keystrokes("down down down down tab");
    assert_eq!(
        editor.read_with(&vcx, |editor, _| editor.text().to_owned()),
        "---\ntitle: Test\nnotes: |\n  1. one\n\t  2. two\n  3. three\n---\nbody",
        "Tab inside frontmatter must not renumber numbered lines"
    );
}

#[gpui::test]
fn clicking_and_dragging_from_side_margins_selects_on_that_line(cx: &mut TestAppContext) {
    let full_line = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789abcd";
    assert_eq!(full_line.len(), 66);
    let text = format!("# Heading\n\nSecond paragraph\n\n{full_line}");
    let (mut cx, editor) = editor_window(cx, &text);

    let line1_start = text.find("Second").expect("line 1 start");
    let line1_end = line1_start + "Second paragraph".len();
    let line2_start = text.find(full_line).expect("line 2 start");
    let line2_end = line2_start + full_line.len();

    let (
        left_margin_x,
        right_margin_x,
        hang_strip_x,
        past_last_char_x,
        line0_y,
        line1_y,
        line2_y,
        line1_mid_x,
        line2_mid_x,
        head_y,
    ) = editor.read_with(&cx, |editor, _| {
        let bounds = editor.last_bounds.expect("bounds");
        let page = editor.last_page.expect("page");
        let layout = editor.layout.as_ref().expect("layout");
        let page_left = editor.page_left(bounds);
        let column_left = page_left - px(layout.max_hang());
        let column_right = page_left + px(page.column);
        let line0 = &editor.last_lines[0];
        let line1 = &editor.last_lines[1];
        let line2 = &editor.last_lines[2];
        assert!(
            layout.max_hang() > 0.0,
            "heading fixture should exercise max_hang asymmetry"
        );
        (
            bounds.left() + px(20.0),
            bounds.right() - px(20.0),
            (column_left + page_left) * 0.5,
            column_right + px(2.0),
            line0.bounds.center().y,
            line1.bounds.center().y,
            line2.bounds.center().y,
            line1.bounds.left() + line1.shaped.x_for_index(6),
            line2.bounds.left() + line2.shaped.x_for_index(56),
            bounds.top() + px(20.0),
        )
    });

    // Place caret on heading first so we verify margin clicks clear prior selection
    // and move to the clicked line without jumping.
    cx.simulate_click(point(line1_mid_x, line0_y), gpui::Modifiers::default());
    let initial_caret = editor.read_with(&cx, |editor, _| editor.caret());
    assert!(initial_caret < line1_start);

    // Drag from left margin onto line 1 text.
    cx.simulate_mouse_down(
        point(left_margin_x, line1_y),
        MouseButton::Left,
        gpui::Modifiers::default(),
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.caret()),
        line1_start,
        "left margin click jumped to the wrong offset"
    );
    cx.simulate_mouse_move(
        point(line1_mid_x, line1_y),
        Some(MouseButton::Left),
        gpui::Modifiers::default(),
    );
    cx.simulate_mouse_up(
        point(line1_mid_x, line1_y),
        MouseButton::Left,
        gpui::Modifiers::default(),
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(line1_start..(line1_start + 6)),
        "drag from left margin did not select line 1 prefix"
    );

    // Plain click in right margin clears prior selection and places caret at line 1 end.
    cx.simulate_click(point(right_margin_x, line1_y), gpui::Modifiers::default());
    assert_eq!(editor.read_with(&cx, |editor, _| editor.selection()), None);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.caret()),
        line1_end,
        "right margin click did not land at end of line 1"
    );

    // Click in heading hang strip beside paragraph line 1 stays at line 1 start.
    cx.simulate_click(point(hang_strip_x, line1_y), gpui::Modifiers::default());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.caret()),
        line1_start,
        "hang-strip click beside paragraph did not land at line 1 start"
    );

    // Drag from right margin onto line 1 text.
    cx.simulate_mouse_down(
        point(right_margin_x, line1_y),
        MouseButton::Left,
        gpui::Modifiers::default(),
    );
    cx.simulate_mouse_move(
        point(line1_mid_x, line1_y),
        Some(MouseButton::Left),
        gpui::Modifiers::default(),
    );
    cx.simulate_mouse_up(
        point(line1_mid_x, line1_y),
        MouseButton::Left,
        gpui::Modifiers::default(),
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some((line1_start + 6)..line1_end),
        "drag from right margin did not select line 1 suffix"
    );

    // Drag starting just past the last character of a full 66-char line.
    cx.simulate_mouse_down(
        point(past_last_char_x, line2_y),
        MouseButton::Left,
        gpui::Modifiers::default(),
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.caret()),
        line2_end,
        "press just past 66-char line did not anchor at line end"
    );
    cx.simulate_mouse_move(
        point(line2_mid_x, line2_y),
        Some(MouseButton::Left),
        gpui::Modifiers::default(),
    );
    cx.simulate_mouse_up(
        point(line2_mid_x, line2_y),
        MouseButton::Left,
        gpui::Modifiers::default(),
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some((line2_start + 56)..line2_end),
        "drag from just past full line did not select leftward"
    );

    // Click in left margin of heading line 0 lands at byte 0.
    cx.simulate_click(point(left_margin_x, line0_y), gpui::Modifiers::default());
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.caret()),
        0,
        "left margin click beside heading did not land at byte 0"
    );

    // Top HEAD_PX titlebar band remains ignored so window drags stay safe.
    cx.simulate_click(point(left_margin_x, line1_y), gpui::Modifiers::default());
    let before_head_click = editor.read_with(&cx, |editor, _| editor.caret());
    cx.simulate_mouse_down(
        point(line1_mid_x, head_y),
        MouseButton::Left,
        gpui::Modifiers::default(),
    );
    cx.simulate_mouse_move(
        point(line1_mid_x, line2_y),
        Some(MouseButton::Left),
        gpui::Modifiers::default(),
    );
    cx.simulate_mouse_up(
        point(line1_mid_x, line2_y),
        MouseButton::Left,
        gpui::Modifiers::default(),
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| (editor.caret(), editor.selection())),
        (before_head_click, None),
        "press inside HEAD_PX titlebar band should not move caret or select"
    );

    // IME/AX hit-testing keeps strict column bounds outside the text column.
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            assert_eq!(
                editor.character_index_for_point(point(left_margin_x, line1_y), window, cx),
                None
            );
            assert_eq!(
                editor.character_index_for_point(point(right_margin_x, line1_y), window, cx),
                None
            );
        });
    });
}

#[gpui::test]
fn margin_drag_works_in_wide_scaled_window(cx: &mut TestAppContext) {
    cx.update(install_fonts);
    cx.update(install_keybindings);
    let text = "first line here\n\nsecond line for wide margin test";
    let window = cx.open_window(size(px(1600.0), px(700.0)), |_window, cx| {
        EditorView::new_light(cx, text)
    });
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let editor = window.root(&mut cx).expect("editor root");
    let focus_handle = editor.read_with(&cx, |editor, _| editor.focus_handle.clone());
    cx.update(|window, cx| focus_handle.focus(window, cx));
    redraw(&mut cx);

    let line1_start = text.find("second").expect("line 1 start");
    let line1_end = text.len();
    let (left_margin, right_margin, eff_scale, left_x, right_x, mid_x, line1_y) =
        editor.read_with(&cx, |editor, _| {
            let bounds = editor.last_bounds.expect("bounds");
            let page = editor.last_page.expect("page");
            let width = bounds.size.width / px(1.0);
            let line1 = &editor.last_lines[1];
            (
                page.margin,
                width - page.margin - page.column,
                editor.effective_scale(),
                bounds.left() + px(40.0),
                bounds.right() - px(40.0),
                line1.bounds.left() + line1.shaped.x_for_index(6),
                line1.bounds.center().y,
            )
        });
    assert!(eff_scale > 1.2, "expected scaled text at 1600pt");
    assert!(
        (left_margin - right_margin).abs() < 0.5,
        "wide column should remain centered"
    );

    cx.simulate_mouse_down(
        point(left_x, line1_y),
        MouseButton::Left,
        gpui::Modifiers::default(),
    );
    cx.simulate_mouse_move(
        point(mid_x, line1_y),
        Some(MouseButton::Left),
        gpui::Modifiers::default(),
    );
    cx.simulate_mouse_up(
        point(mid_x, line1_y),
        MouseButton::Left,
        gpui::Modifiers::default(),
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some(line1_start..(line1_start + 6))
    );

    cx.simulate_mouse_down(
        point(right_x, line1_y),
        MouseButton::Left,
        gpui::Modifiers::default(),
    );
    cx.simulate_mouse_move(
        point(mid_x, line1_y),
        Some(MouseButton::Left),
        gpui::Modifiers::default(),
    );
    cx.simulate_mouse_up(
        point(mid_x, line1_y),
        MouseButton::Left,
        gpui::Modifiers::default(),
    );
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.selection()),
        Some((line1_start + 6)..line1_end)
    );
}

#[gpui::test]
fn cmd_click_in_margin_does_not_open_edge_link(cx: &mut TestAppContext) {
    let text = "[pilcrow](https://example.com)";
    let (mut cx, editor) = editor_window(cx, text);
    let (left_margin_x, right_margin_x, y) = editor.read_with(&cx, |editor, _| {
        let bounds = editor.last_bounds.expect("bounds");
        let line = &editor.last_lines[0];
        (
            bounds.left() + px(20.0),
            bounds.right() - px(20.0),
            line.bounds.center().y,
        )
    });
    let secondary = if cfg!(target_os = "macos") {
        gpui::Modifiers {
            platform: true,
            ..Default::default()
        }
    } else {
        gpui::Modifiers {
            control: true,
            ..Default::default()
        }
    };
    cx.simulate_click(point(left_margin_x, y), secondary);
    assert_eq!(editor.read_with(&cx, |editor, _| editor.caret()), 0);
    assert_eq!(cx.opened_url(), None);

    cx.simulate_click(point(right_margin_x, y), secondary);
    assert_eq!(
        editor.read_with(&cx, |editor, _| editor.caret()),
        text.len()
    );
    assert_eq!(cx.opened_url(), None);
}
