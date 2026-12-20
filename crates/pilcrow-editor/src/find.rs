//! Find-bar state. The query and replacement are transient view state, never
//! document bytes, history steps or autosave payloads.

use std::ops::Range;

use pilcrow_core::buffer::boundary_at_or_before;

/// Which find-bar field owns typed characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FindField {
    Query,
    Replacement,
}

impl FindField {
    pub(crate) fn index(self) -> usize {
        match self {
            FindField::Query => 0,
            FindField::Replacement => 1,
        }
    }
}

/// One live IME composition inside a find-bar field.
#[derive(Clone, Debug)]
pub(crate) struct FindComposition {
    pub(crate) field: FindField,
    pub(crate) start: usize,
    pub(crate) original: String,
    pub(crate) current_len: usize,
    pub(crate) cursor_before: usize,
    pub(crate) anchor_before: Option<usize>,
    pub(crate) committed: bool,
}

/// The in-editor find bar. The query is not a document: it disappears when the
/// bar closes and never enters history or autosave.
#[derive(Clone, Debug)]
pub(crate) struct FindState {
    pub(crate) query: String,
    pub(crate) replacement: String,
    pub(crate) field: FindField,
    pub(crate) query_cursor: usize,
    pub(crate) query_anchor: Option<usize>,
    pub(crate) replacement_cursor: usize,
    pub(crate) replacement_anchor: Option<usize>,
    pub(crate) matches: Vec<Range<usize>>,
    pub(crate) active: Option<usize>,
    /// Typed characters go to the bar. Clicking the page clears this while
    /// leaving the bar open.
    pub(crate) editing: bool,
    pub(crate) case_sensitive: bool,
    /// Set when Replace / Replace All mutates the document so immediate Cmd+Z
    /// undoes that replacement without leaving the find bar.
    pub(crate) replaced_document: bool,
    /// Active IME marked range inside `self.field`.
    pub(crate) marked: Option<Range<usize>>,
    /// Active IME composition inside the bar, if any.
    pub(crate) composition: Option<FindComposition>,
    /// True while dragging a mouse selection inside a find field.
    pub(crate) drag_selecting: bool,
    /// Byte offset where the current mouse drag began.
    pub(crate) drag_anchor: Option<usize>,
}

impl FindState {
    pub(crate) fn cursor(&self) -> usize {
        match self.field {
            FindField::Query => self.query_cursor,
            FindField::Replacement => self.replacement_cursor,
        }
    }

    pub(crate) fn cursor_mut(&mut self) -> &mut usize {
        match self.field {
            FindField::Query => &mut self.query_cursor,
            FindField::Replacement => &mut self.replacement_cursor,
        }
    }

    pub(crate) fn anchor(&self) -> Option<usize> {
        match self.field {
            FindField::Query => self.query_anchor,
            FindField::Replacement => self.replacement_anchor,
        }
    }

    pub(crate) fn anchor_mut(&mut self) -> &mut Option<usize> {
        match self.field {
            FindField::Query => &mut self.query_anchor,
            FindField::Replacement => &mut self.replacement_anchor,
        }
    }

    pub(crate) fn ime_owns_movement(&self) -> bool {
        self.marked.is_some()
            || self
                .composition
                .as_ref()
                .is_some_and(|comp| !comp.committed && comp.field == self.field)
    }

    pub(crate) fn field_value(&self, field: FindField) -> &str {
        match field {
            FindField::Query => &self.query,
            FindField::Replacement => &self.replacement,
        }
    }

    pub(crate) fn field_selection(&self, field: FindField) -> Option<Range<usize>> {
        let value = self.field_value(field);
        let (cursor, anchor) = match field {
            FindField::Query => (self.query_cursor, self.query_anchor),
            FindField::Replacement => (self.replacement_cursor, self.replacement_anchor),
        };
        let cursor = boundary_at_or_before(value, cursor.min(value.len()));
        let anchor = boundary_at_or_before(value, anchor?.min(value.len()));
        (anchor != cursor).then(|| anchor.min(cursor)..anchor.max(cursor))
    }

    pub(crate) fn field_cursor(&self, field: FindField) -> usize {
        let value = self.field_value(field);
        let cursor = match field {
            FindField::Query => self.query_cursor,
            FindField::Replacement => self.replacement_cursor,
        };
        boundary_at_or_before(value, cursor.min(value.len()))
    }

    pub(crate) fn value(&self) -> &str {
        match self.field {
            FindField::Query => &self.query,
            FindField::Replacement => &self.replacement,
        }
    }

    pub(crate) fn value_mut(&mut self) -> &mut String {
        match self.field {
            FindField::Query => &mut self.query,
            FindField::Replacement => &mut self.replacement,
        }
    }

    pub(crate) fn selection(&self) -> Option<Range<usize>> {
        self.field_selection(self.field)
    }

    pub(crate) fn selection_range(&self) -> Range<usize> {
        self.selection().unwrap_or_else(|| {
            let cursor = self.field_cursor(self.field);
            cursor..cursor
        })
    }

    pub(crate) fn is_reversed(&self) -> bool {
        let cursor = self.field_cursor(self.field);
        self.anchor().is_some_and(|anchor| anchor > cursor)
    }

    pub(crate) fn selected_text(&self) -> &str {
        let range = self.selection_range();
        &self.value()[range]
    }

    pub(crate) fn set_cursor(&mut self, at: usize) {
        let clamped = boundary_at_or_before(self.value(), at.min(self.value().len()));
        *self.cursor_mut() = clamped;
        *self.anchor_mut() = None;
    }

    pub(crate) fn set_selection(&mut self, anchor: Option<usize>, cursor: usize) {
        let len = self.value().len();
        let cursor = boundary_at_or_before(self.value(), cursor.min(len));
        let anchor = anchor
            .map(|a| boundary_at_or_before(self.value(), a.min(len)))
            .filter(|a| *a != cursor);
        *self.cursor_mut() = cursor;
        *self.anchor_mut() = anchor;
    }

    pub(crate) fn select_all(&mut self) {
        let len = self.value().len();
        *self.anchor_mut() = (len > 0).then_some(0);
        *self.cursor_mut() = len;
    }

    pub(crate) fn replace_range(&mut self, range: Range<usize>, text: &str) -> Range<usize> {
        let len = self.value().len();
        let mut start = boundary_at_or_before(self.value(), range.start.min(len));
        let mut end = boundary_at_or_before(self.value(), range.end.min(len));
        if start > end {
            std::mem::swap(&mut start, &mut end);
        }
        self.value_mut().replace_range(start..end, text);
        *self.cursor_mut() = start + text.len();
        *self.anchor_mut() = None;
        start..end
    }

    pub(crate) fn replace_selection(&mut self, text: &str) -> Range<usize> {
        let range = self.selection_range();
        self.replace_range(range, text)
    }

    pub(crate) fn normalize_for_field(field: FindField, text: &str) -> String {
        match field {
            FindField::Query => text.replace(['\n', '\r'], " "),
            FindField::Replacement => text.replace("\r\n", "\n"),
        }
    }

    pub(crate) fn finish_composition(&mut self) -> bool {
        let had = self.composition.is_some() || self.marked.is_some();
        self.composition = None;
        self.marked = None;
        had
    }

    pub(crate) fn cancel_composition(&mut self) -> bool {
        self.marked = None;
        let Some(comp) = self.composition.take() else {
            return false;
        };
        let target = match comp.field {
            FindField::Query => &mut self.query,
            FindField::Replacement => &mut self.replacement,
        };
        let start = boundary_at_or_before(target, comp.start.min(target.len()));
        let end = boundary_at_or_before(
            target,
            start.saturating_add(comp.current_len).min(target.len()),
        )
        .max(start);
        target.replace_range(start..end, &comp.original);
        let cursor = boundary_at_or_before(target, comp.cursor_before.min(target.len()));
        let anchor = comp
            .anchor_before
            .map(|a| boundary_at_or_before(target, a.min(target.len())))
            .filter(|a| *a != cursor);
        match comp.field {
            FindField::Query => {
                self.query_cursor = cursor;
                self.query_anchor = anchor;
            }
            FindField::Replacement => {
                self.replacement_cursor = cursor;
                self.replacement_anchor = anchor;
            }
        }
        comp.field == FindField::Query
    }

    pub(crate) fn new(
        query: String,
        replacement: String,
        field: FindField,
        case_sensitive: bool,
    ) -> Self {
        let query_cursor = query.len();
        let replacement_cursor = replacement.len();
        Self {
            query,
            replacement,
            field,
            query_cursor,
            query_anchor: None,
            replacement_cursor,
            replacement_anchor: None,
            matches: Vec::new(),
            active: None,
            editing: true,
            case_sensitive,
            replaced_document: false,
            marked: None,
            composition: None,
            drag_selecting: false,
            drag_anchor: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_field_keeps_its_own_cursor_and_anchor() {
        let mut find = FindState::new("cat".into(), "dog".into(), FindField::Query, false);
        assert_eq!(find.cursor(), 3);
        assert_eq!(find.anchor(), None);
        find.set_selection(Some(0), 2);
        assert_eq!(find.selected_text(), "ca");
        find.field = FindField::Replacement;
        assert_eq!(find.value(), "dog");
        assert_eq!(find.cursor(), 3);
        assert_eq!(find.selection(), None);
        find.select_all();
        assert_eq!(find.selected_text(), "dog");
        find.field = FindField::Query;
        assert_eq!(find.selected_text(), "ca");
        find.replace_selection("f");
        assert_eq!(find.value(), "ft");
        assert_eq!(find.cursor(), 1);
        assert_eq!(find.selection(), None);
    }

    #[test]
    fn selection_and_composition_cancel_snap_to_utf8_boundaries() {
        let mut find = FindState::new("café".into(), String::new(), FindField::Query, false);
        find.set_selection(Some(4), 1);
        assert_eq!(find.selection(), Some(1..3));
        assert!(find.is_reversed());
        find.composition = Some(FindComposition {
            field: FindField::Query,
            start: 1,
            original: "af".into(),
            current_len: 2,
            cursor_before: 3,
            anchor_before: Some(1),
            committed: false,
        });
        find.replace_range(1..3, "日");
        assert_eq!(find.value(), "c日é");
        if let Some(comp) = find.composition.as_mut() {
            comp.current_len = "日".len();
        }
        find.marked = Some(1..4);
        assert!(find.cancel_composition());
        assert_eq!(find.value(), "café");
        assert_eq!(find.selection(), Some(1..3));
        assert_eq!(find.marked, None);
        assert!(find.composition.is_none());
    }
}
