//! Plain data types for `expression_shapes`: key-building buffer over a retained shape table.
use ryo_language::Position;
use ryo_language::author::concepts::keys::types::RetainedKeyIndex;
use ryo_language::author::concepts::keys::types::ShapeWord;
use ryo_language::author::concepts::keys::types::StructuralKeySlot;

/// Whether every shape word pushed into the retained index fit within index limits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum KeyCompleteness {
    /// Every word fit cleanly.
    #[default]
    Whole,
    /// At least one word exceeded index capacity.
    Partial,
}

/// Retained-index buffer collecting shape words for one node.
#[derive(Debug)]
pub(crate) struct ShapeKeyBuffer<'i> {
    /// Arena for the current node's words.
    pub index: &'i mut RetainedKeyIndex<Position, ShapeWord>,
    /// Read-only classes already assigned to this node's children.
    pub classes: &'i [StructuralKeySlot],
    /// Whether every word fit without exceeding index limits.
    pub completeness: KeyCompleteness,
}
