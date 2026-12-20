//! Retained indexes, populated only by requested relations.
use crate::domain::syntax::types::LiteralBuffer;
use ryo_language::author::concepts::keys::types::{KeyBatch, RetainedKeyIndex, ShapeWord};
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::{Offset, Position};

#[derive(Debug, Default)]
/// Lazy indexes shared by requested relations in a single visit.
pub(crate) struct ReadIndexes {
    /// One decoded literal, consumed before reading the next.
    pub(crate) literal: LiteralBuffer,
    /// Reusable structural keys.
    pub(crate) keys: RetainedKeyIndex<Position, ShapeWord>,
    /// Representative for each outer node.
    pub(crate) classes: Vec<Option<Position>>,
    /// Cached completion status for this file.
    pub(crate) prepared: Option<KeyBatch>,
    /// Local words for structural equality.
    pub(crate) shape_words: Symbols,
    /// Source offsets of line starts.
    pub(crate) line_starts: Vec<Offset>,
}
