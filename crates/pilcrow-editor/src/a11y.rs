//! AccessKit publishing for the writing page.
//!
//! The page wrapper owns the text-input role; the custom paint element does
//! not publish a second node. These helpers keep character/UTF-8 conversion in
//! one place for the tree and for incoming actions.

use std::rc::Rc;

use gpui::{A11ySubtreeBuilder, Role, SharedString, accesskit};

/// Cached AccessKit snapshot keyed by buffer revision and selection so
/// unchanged frames do not clone the document or recompute character lengths.
#[derive(Clone, Debug)]
pub(crate) struct A11yCache {
    pub(crate) revision: u64,
    pub(crate) value: SharedString,
    pub(crate) lengths: Rc<Vec<u8>>,
    pub(crate) caret: usize,
    pub(crate) anchor: Option<usize>,
    pub(crate) focus_index: usize,
    pub(crate) anchor_index: usize,
}

impl A11yCache {
    pub(crate) fn refresh(
        slot: &mut Option<Self>,
        revision: u64,
        text: &str,
        caret: usize,
        anchor: Option<usize>,
    ) -> Self {
        if let Some(cached) = slot.as_mut()
            && cached.revision == revision
        {
            if cached.caret != caret || cached.anchor != anchor {
                let (focus_index, anchor_index) = selection_indices(text, caret, anchor);
                cached.caret = caret;
                cached.anchor = anchor;
                cached.focus_index = focus_index;
                cached.anchor_index = anchor_index;
            }
            return cached.clone();
        }
        let (lengths, focus_index, anchor_index) = text_metrics(text, caret, anchor);
        let built = Self {
            revision,
            value: SharedString::from(text.to_owned()),
            lengths: Rc::new(lengths),
            caret,
            anchor,
            focus_index,
            anchor_index,
        };
        *slot = Some(built.clone());
        built
    }
}

/// Publish the cached document snapshot as one AccessKit text run and select
/// the caret and anchor on it.
pub(crate) fn publish_text_run(builder: &mut A11ySubtreeBuilder, snapshot: &A11yCache) {
    let mut run = accesskit::Node::new(Role::TextRun);
    run.set_value(snapshot.value.as_ref());
    run.set_character_lengths(snapshot.lengths.as_slice());
    let run_id = builder.synthetic_node_id(0);
    builder.push_child(run_id, run);
    let caret = accesskit::TextPosition {
        node: run_id,
        character_index: snapshot.focus_index,
    };
    let anchor = accesskit::TextPosition {
        node: run_id,
        character_index: snapshot.anchor_index,
    };
    builder
        .parent_node()
        .set_text_selection(accesskit::TextSelection {
            anchor,
            focus: caret,
        });
    builder.parent_node().set_value(snapshot.value.as_ref());
}

/// Convert an AccessKit character index to a UTF-8 byte offset.
pub(crate) fn byte_for_character(text: &str, character: usize) -> usize {
    text.char_indices()
        .nth(character)
        .map_or(text.len(), |(byte, _)| byte)
}

fn selection_indices(text: &str, caret: usize, anchor: Option<usize>) -> (usize, usize) {
    let caret = pilcrow_core::boundary_at_or_before(text, caret);
    let anchor = pilcrow_core::boundary_at_or_before(text, anchor.unwrap_or(caret));
    (
        text[..caret].chars().count(),
        text[..anchor].chars().count(),
    )
}

/// Character lengths and selection positions for an AccessKit text run.
pub(crate) fn text_metrics(
    text: &str,
    caret: usize,
    anchor: Option<usize>,
) -> (Vec<u8>, usize, usize) {
    let (focus_index, anchor_index) = selection_indices(text, caret, anchor);
    (
        text.chars().map(|ch| ch.len_utf8() as u8).collect(),
        focus_index,
        anchor_index,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metrics_use_character_lengths_and_selection_positions() {
        let text = "aに😀";
        let (lengths, focus, anchor) = text_metrics(text, 4, Some(1));
        assert_eq!(lengths, vec![1, 3, 4]);
        assert_eq!(focus, 2);
        assert_eq!(anchor, 1);

        let (_, focus, anchor) = text_metrics(text, 2, Some(5));
        assert_eq!(focus, 1);
        assert_eq!(anchor, 2);

        let (_, focus, anchor) = text_metrics(text, text.len() + 99, None);
        assert_eq!(focus, 3);
        assert_eq!(anchor, 3);
        assert_eq!(byte_for_character(text, 2), 4);
        assert_eq!(byte_for_character(text, 99), text.len());
    }

    #[test]
    fn cache_reuses_buffers_across_selection_moves_and_rebuilds_on_revision() {
        let mut slot = None;
        let first = A11yCache::refresh(&mut slot, 1, "aに😀", 4, None);
        assert_eq!(first.focus_index, 2);
        assert_eq!(first.anchor_index, 2);

        let moved = A11yCache::refresh(&mut slot, 1, "aに😀", 1, Some(4));
        assert!(Rc::ptr_eq(&first.lengths, &moved.lengths));
        assert_eq!(moved.value, first.value);
        assert_eq!(moved.focus_index, 1);
        assert_eq!(moved.anchor_index, 2);

        let rebuilt = A11yCache::refresh(&mut slot, 2, "next", 4, None);
        assert!(!Rc::ptr_eq(&first.lengths, &rebuilt.lengths));
        assert_eq!(rebuilt.value.as_ref(), "next");
        assert_eq!(rebuilt.focus_index, 4);
    }

    #[test]
    fn reversed_selection_preserves_anchor_and_focus_in_character_indices() {
        let text = "Hello — 世界";
        let start_byte = text.find('—').expect("em dash");
        let end_byte = start_byte + '—'.len_utf8() + 1 + '世'.len_utf8();
        let mut slot = None;
        let snapshot = A11yCache::refresh(&mut slot, 1, text, start_byte, Some(end_byte));
        assert_eq!(snapshot.focus_index, 6);
        assert_eq!(snapshot.anchor_index, 9);
        assert_eq!(
            snapshot
                .lengths
                .iter()
                .copied()
                .map(usize::from)
                .sum::<usize>(),
            text.len()
        );
        assert_eq!(byte_for_character(text, snapshot.focus_index), start_byte);
        assert_eq!(byte_for_character(text, snapshot.anchor_index), end_byte);
    }
}
