//! Retained indexes, populated only by requested relations.
use crate::domain::syntax::types::LiteralBuffer;
use ryo_language::author::concepts::keys::types::{KeyBatch, RetainedKeyIndex, ShapeWord};
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::{Offset, Position};

/// Representative node for a classified syntax element.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RustShapeClass {
    /// Representative position of the element's structural equivalence class.
    Representative(Position),
    /// Element has not been assigned a structural class.
    Unclassified,
}

#[derive(Debug, Default)]
/// Lazy indexes shared by requested relations in a single visit.
pub(crate) struct ReadIndexes {
    /// One decoded literal, consumed before reading the next.
    pub(crate) literal: LiteralBuffer,
    /// Reusable structural keys.
    pub(crate) keys: RetainedKeyIndex<Position, ShapeWord>,
    /// Representative for each outer node.
    pub(crate) classes: Vec<RustShapeClass>,
    /// Cached completion status for this file.
    pub(crate) prepared: Option<KeyBatch>,
    /// Local words for structural equality.
    pub(crate) shape_words: Symbols,
    /// Source offsets of line starts.
    pub(crate) line_starts: Vec<Offset>,
}
