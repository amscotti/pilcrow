//! List markers read from the bytes of one source line.
//!
//! Enter continues a list only when the marker is literally there. The block
//! scanner's kind is a rendering decision; inventing a marker would create
//! Markdown the file does not contain.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub indent: usize,
    pub marker_end: usize,
    pub ordered: bool,
    pub number: usize,
    pub punct: u8,
    pub bullet: u8,
    pub task: bool,
    pub checked: bool,
}

fn space(byte: u8) -> bool {
    byte == b' ' || byte == b'\t'
}

/// Parse the list marker at the head of a line. `marker_end` includes the
/// separator's trailing space and, for a task, the task box.
pub fn parse(line: &[u8]) -> Option<Item> {
    let mut i = 0;
    while i < line.len() && space(line[i]) {
        i += 1;
    }
    if i >= line.len() {
        return None;
    }

    let mut item = Item {
        indent: i,
        marker_end: 0,
        ordered: false,
        number: 0,
        punct: b'.',
        bullet: b'-',
        task: false,
        checked: false,
    };
    if matches!(line[i], b'-' | b'*' | b'+') {
        if i + 1 >= line.len() || !space(line[i + 1]) {
            return None;
        }
        item.bullet = line[i];
        item.marker_end = i + 2;
    } else {
        let mut j = i;
        while j < line.len() && line[j].is_ascii_digit() {
            j += 1;
        }
        if j == i || j >= line.len() || !matches!(line[j], b'.' | b')') {
            return None;
        }
        if j + 1 >= line.len() || !space(line[j + 1]) {
            return None;
        }
        item.ordered = true;
        item.number = std::str::from_utf8(&line[i..j]).ok()?.parse().ok()?;
        if item.number == usize::MAX {
            return None;
        }
        item.punct = line[j];
        item.marker_end = j + 2;
    }

    let at = item.marker_end;
    if at + 2 < line.len()
        && line[at] == b'['
        && matches!(line[at + 1], b' ' | b'x' | b'X')
        && line[at + 2] == b']'
        && (at + 3 >= line.len() || space(line[at + 3]))
    {
        item.task = true;
        item.checked = matches!(line[at + 1], b'x' | b'X');
        item.marker_end += 3;
        if item.marker_end < line.len() && space(line[item.marker_end]) {
            item.marker_end += 1;
        }
    }
    if item.marker_end < line.len() && space(line[item.marker_end]) {
        item.marker_end += 1;
    }
    Some(item)
}

/// The marker for the next item: same indentation and punctuation, the next
/// number, and an empty task box.
pub fn next_marker(line: &str, item: Item) -> String {
    let mut marker = String::with_capacity(item.indent + 16);
    marker.push_str(&line[..item.indent.min(line.len())]);
    if item.ordered {
        marker.push_str(&(item.number.saturating_add(1)).to_string());
        marker.push(item.punct as char);
    } else {
        marker.push(item.bullet as char);
    }
    marker.push(' ');
    if item.task {
        marker.push_str("[ ] ");
    }
    marker
}

/// Parse leading blockquote markers (including nested `> > `) on one line.
/// Returns `(marker_end, continuation)` where `marker_end` is the byte offset
/// past the final marker's optional space/tab and `continuation` is the prefix
/// to insert on the next line (always ending in whitespace).
pub fn quote_prefix(line: &str) -> Option<(usize, String)> {
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut depth = 0usize;
    while i < bytes.len() {
        let mut spaces = 0;
        while i + spaces < bytes.len() && spaces < 3 && bytes[i + spaces] == b' ' {
            spaces += 1;
        }
        if bytes.get(i + spaces) != Some(&b'>') {
            break;
        }
        i += spaces + 1;
        depth += 1;
        if matches!(bytes.get(i), Some(b' ' | b'\t')) {
            i += 1;
        }
    }
    if depth == 0 {
        return None;
    }
    let mut continuation = String::with_capacity(i + 1);
    continuation.push_str(&line[..i]);
    if !continuation.ends_with([' ', '\t']) {
        continuation.push(' ');
    }
    Some((i, continuation))
}

fn indent_cols(line: &[u8]) -> usize {
    let mut cols = 0;
    for &byte in line {
        match byte {
            b' ' => cols += 1,
            b'\t' => cols += 4,
            _ => break,
        }
    }
    cols
}

fn is_fence_delimiter(line: &[u8]) -> bool {
    let trimmed = line
        .iter()
        .position(|&b| !space(b))
        .map_or(&[][..], |i| &line[i..]);
    trimmed.starts_with(b"```") || trimmed.starts_with(b"~~~")
}

fn line_bounds(bytes: &[u8], offset: usize) -> (usize, usize) {
    let start = bytes[..offset]
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(0, |i| i + 1);
    let end = bytes[offset..]
        .iter()
        .position(|&b| b == b'\n')
        .map_or(bytes.len(), |i| offset + i);
    (start, end)
}

fn prev_line_bounds(bytes: &[u8], line_start: usize) -> Option<(usize, usize)> {
    if line_start == 0 {
        return None;
    }
    let end = line_start - 1;
    let start = bytes[..end]
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(0, |i| i + 1);
    Some((start, end))
}

fn next_line_bounds(bytes: &[u8], line_end: usize) -> Option<(usize, usize)> {
    if line_end >= bytes.len() {
        return None;
    }
    let start = line_end + 1;
    let end = bytes[start..]
        .iter()
        .position(|&b| b == b'\n')
        .map_or(bytes.len(), |i| start + i);
    Some((start, end))
}

fn is_list_or_cont_bytes(line: &[u8]) -> bool {
    let raw = line.strip_suffix(b"\r").unwrap_or(line);
    if raw.iter().all(|&b| space(b)) || is_fence_delimiter(raw) {
        return false;
    }
    parse(raw).is_some() || indent_cols(raw) >= 2
}

/// Byte span of the contiguous list run containing `anchor_offset` (lines of
/// list items and indented continuation lines, bounded by blank lines, fences,
/// or unindented non-list lines). Walks outward from `anchor_offset` in
/// O(run_len) time with no full-document scan or allocation.
pub fn contiguous_list_run(text: &str, anchor_offset: usize) -> Option<std::ops::Range<usize>> {
    if text.is_empty() {
        return None;
    }
    let bytes = text.as_bytes();
    let clamped = crate::buffer::boundary_at_or_before(text, anchor_offset.min(text.len()));
    let (anchor_start, anchor_end) = line_bounds(bytes, clamped);

    if !is_list_or_cont_bytes(&bytes[anchor_start..anchor_end]) {
        return None;
    }

    let mut first_start = anchor_start;
    let mut first_end = anchor_end;
    while let Some((ps, pe)) = prev_line_bounds(bytes, first_start) {
        if !is_list_or_cont_bytes(&bytes[ps..pe]) {
            break;
        }
        first_start = ps;
        first_end = pe;
    }

    // Trim any leading non-list indented lines before the first actual list item.
    loop {
        let raw = bytes[first_start..first_end]
            .strip_suffix(b"\r")
            .unwrap_or(&bytes[first_start..first_end]);
        if parse(raw).is_some() {
            break;
        }
        if first_start >= anchor_start {
            return None;
        }
        let (ns, ne) = next_line_bounds(bytes, first_end)?;
        first_start = ns;
        first_end = ne;
    }

    let mut last_end = anchor_end;
    while let Some((ns, ne)) = next_line_bounds(bytes, last_end) {
        if !is_list_or_cont_bytes(&bytes[ns..ne]) {
            break;
        }
        last_end = ne;
    }
    Some(first_start..last_end)
}

/// Result of renumbering the contiguous ordered-list run around an edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenumberEdit {
    pub range: std::ops::Range<usize>,
    pub replacement: String,
    pub mapped_offsets: Vec<usize>,
}

/// Renumber contiguous ordered-list items in the list run containing
/// `anchor_offset`. When `reset_nested` is true (used after Tab/Shift+Tab),
/// nested sub-lists start from `1`; when false (used after Return), each level
/// keeps its first item's existing starting number.
pub fn renumber_ordered_run(
    text: &str,
    anchor_offset: usize,
    reset_nested: bool,
    offsets: &[usize],
) -> Option<RenumberEdit> {
    let run = contiguous_list_run(text, anchor_offset)?;
    let slice = &text[run.clone()];
    // Stack entries: `(indent_cols, Some((next_number, punct)) for ordered | None for bullet)`
    let mut stack: Vec<(usize, Option<(usize, u8)>)> = Vec::new();
    let mut edits: Vec<(usize, usize, String)> = Vec::new();

    let mut line_start = run.start;
    for raw_line in slice.split('\n') {
        let line_bytes = raw_line.trim_end_matches('\r').as_bytes();
        if let Some(item) = parse(line_bytes) {
            let cols = indent_cols(line_bytes);
            while stack.last().is_some_and(|&(top_cols, _)| top_cols > cols) {
                stack.pop();
            }
            if item.ordered {
                let mut digits_end = item.indent;
                while digits_end < line_bytes.len() && line_bytes[digits_end].is_ascii_digit() {
                    digits_end += 1;
                }
                let expected = if let Some(&(top_cols, state)) = stack.last()
                    && top_cols == cols
                {
                    match state {
                        Some((next_num, punct)) if punct == item.punct => {
                            if let Some(top) = stack.last_mut() {
                                top.1 = Some((next_num.saturating_add(1), punct));
                            }
                            next_num
                        }
                        _ => {
                            let start_num = if reset_nested && stack.len() > 1 {
                                1
                            } else {
                                item.number
                            };
                            if let Some(top) = stack.last_mut() {
                                top.1 = Some((start_num.saturating_add(1), item.punct));
                            }
                            start_num
                        }
                    }
                } else {
                    let start_num = if reset_nested && !stack.is_empty() {
                        1
                    } else {
                        item.number
                    };
                    stack.push((cols, Some((start_num.saturating_add(1), item.punct))));
                    start_num
                };
                if expected != item.number {
                    edits.push((
                        line_start + item.indent,
                        line_start + digits_end,
                        expected.to_string(),
                    ));
                }
            } else if stack.last().is_some_and(|&(top_cols, _)| top_cols == cols) {
                if let Some(top) = stack.last_mut() {
                    top.1 = None;
                }
            } else {
                stack.push((cols, None));
            }
        }
        line_start += raw_line.len() + 1;
    }

    if edits.is_empty() {
        return None;
    }

    let mut replacement = String::with_capacity(slice.len() + 16);
    let mut cursor = run.start;
    for &(start, end, ref rep) in &edits {
        replacement.push_str(&text[cursor..start]);
        replacement.push_str(rep);
        cursor = end;
    }
    replacement.push_str(&text[cursor..run.end]);

    let mapped_offsets = offsets
        .iter()
        .map(|&pos| {
            let mut delta: isize = 0;
            for &(start, end, ref rep) in &edits {
                if pos < start {
                    break;
                } else if pos < end {
                    let within = (pos - start).min(rep.len());
                    return (start as isize + delta + within as isize).max(0) as usize;
                } else {
                    delta += rep.len() as isize - (end - start) as isize;
                }
            }
            (pos as isize + delta).max(0) as usize
        })
        .collect();

    Some(RenumberEdit {
        range: run,
        replacement,
        mapped_offsets,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bullets_ordered_tasks_and_nesting() {
        let item = parse(b"- [ ] task").expect("task");
        assert!(item.task);
        assert!(!item.checked);
        assert_eq!(item.marker_end, 6);
        assert_eq!(item.indent, 0);

        let item = parse(b"  2) item").expect("ordered");
        assert!(item.ordered);
        assert_eq!(item.number, 2);
        assert_eq!(item.punct, b')');
        assert_eq!(item.indent, 2);
        assert_eq!(item.marker_end, 5);

        assert!(parse(b"plain").is_none());
        assert!(parse(b"-no space").is_none());
    }

    #[test]
    fn next_marker_continues_numbering_and_resets_tasks() {
        let line = "  - [x] done";
        let item = parse(line.as_bytes()).expect("task");
        assert_eq!(next_marker(line, item), "  - [ ] ");

        let line = "3. item";
        let item = parse(line.as_bytes()).expect("ordered");
        assert_eq!(next_marker(line, item), "4. ");
    }

    #[test]
    fn quote_prefix_handles_single_nested_and_empty_quotes() {
        assert_eq!(quote_prefix("> hello"), Some((2, "> ".to_owned())));
        assert_eq!(quote_prefix("> > nested"), Some((4, "> > ".to_owned())));
        assert_eq!(quote_prefix(">> tight"), Some((3, ">> ".to_owned())));
        assert_eq!(quote_prefix(">nospace"), Some((1, "> ".to_owned())));
        assert_eq!(quote_prefix("  > indented"), Some((4, "  > ".to_owned())));
        assert_eq!(quote_prefix("> "), Some((2, "> ".to_owned())));
        assert_eq!(quote_prefix("plain"), None);
        assert_eq!(quote_prefix("    > code"), None);
    }

    #[test]
    fn renumber_ordered_run_fixes_middle_insert_and_preserves_custom_start() {
        let text = "1. one\n2. \n2. two\n3. three";
        let caret = "1. one\n2. ".len();
        let edit = renumber_ordered_run(text, caret, false, &[caret]).expect("renumber");
        assert_eq!(edit.range, 0..text.len());
        assert_eq!(edit.replacement, "1. one\n2. \n3. two\n4. three");
        assert_eq!(edit.mapped_offsets, vec![caret]);

        // Preserves custom starting number.
        let custom = "5. five\n6. \n6. six\n7. seven";
        let edit = renumber_ordered_run(custom, 8, false, &[11]).expect("renumber");
        assert_eq!(edit.replacement, "5. five\n6. \n7. six\n8. seven");
        assert_eq!(edit.mapped_offsets, vec![11]);

        // Already sequential returns None.
        assert_eq!(
            renumber_ordered_run("1. a\n2. b\n3. c", 0, false, &[]),
            None
        );
    }

    #[test]
    fn renumber_ordered_run_handles_nested_tab_and_shift_tab_and_width_changes() {
        // Tabbed `2. two` under `1. one` resets nested sub-list to 1 and closes outer gap.
        let indented = "1. one\n  2. two\n3. three";
        let caret = "1. one\n  2. t".len();
        let edit = renumber_ordered_run(indented, 9, true, &[caret]).expect("renumber");
        assert_eq!(edit.replacement, "1. one\n  1. two\n2. three");
        assert_eq!(edit.mapped_offsets, vec![caret]);

        // Shift+Tab on `  1. two` merges back into outer list and resets orphaned child.
        let outdented = "1. one\n1. two\n  2. three\n2. four";
        let edit = renumber_ordered_run(outdented, 8, true, &[8]).expect("renumber");
        assert_eq!(edit.replacement, "1. one\n2. two\n  1. three\n3. four");

        // Digit width change (9. -> 10.) shifts caret accurately, including
        // when the caret sits right after the digits (`9|. b` -> `10|. b`).
        let wide = "9. a\n9. b";
        let at_digit_start = "9. a\n".len();
        let after_digits = "9. a\n9".len();
        let caret = wide.len(); // end of "9. b"
        let edit = renumber_ordered_run(wide, 6, false, &[at_digit_start, after_digits, caret])
            .expect("renumber");
        assert_eq!(edit.replacement, "9. a\n10. b");
        assert_eq!(
            edit.mapped_offsets,
            vec![at_digit_start, after_digits + 1, caret + 1]
        );

        // Digit width shrink (10. -> 9.) maps start, interior, and after-digits.
        let shrink = "8. a\n10. b";
        let start_d = "8. a\n".len();
        let mid_d = start_d + 1;
        let end_d = start_d + 2;
        let edit =
            renumber_ordered_run(shrink, start_d, false, &[start_d, mid_d, end_d]).expect("shrink");
        assert_eq!(edit.replacement, "8. a\n9. b");
        assert_eq!(edit.mapped_offsets, vec![start_d, start_d + 1, end_d - 1]);

        // Stops at blank lines and leaves separate lists untouched.
        let separate = "1. a\n1. b\n\n9. untouched\n9. untouched";
        let edit = renumber_ordered_run(separate, 0, false, &[]).expect("renumber");
        assert_eq!(edit.range, 0.."1. a\n1. b".len());
        assert_eq!(edit.replacement, "1. a\n2. b");

        // Leading indented non-list lines before the first list item are trimmed;
        // pure indented prose with no list item returns None.
        assert_eq!(contiguous_list_run("  indented\n  still indented", 4), None);
        let with_leading_indent = "  indented\n1. a\n2. b";
        assert_eq!(
            contiguous_list_run(with_leading_indent, 12),
            Some("  indented\n".len()..with_leading_indent.len())
        );
    }
}
