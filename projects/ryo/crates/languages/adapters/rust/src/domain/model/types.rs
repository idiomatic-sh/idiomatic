//! The types of the `model` concept: plain data, public fields and derives, with no constructor and no inherent impl. What the
//! language's readers work out of a file once, on the first read that asks.

use ryo_language::{Offset, Position, RetainedKeyIndex, ShapeWord};

/// Retained shape-key index and per-position equivalence class table reused across files for
/// direct `FileTree`-backed `expression_shape` fills.
#[derive(Debug, Default)]
pub(crate) struct ShapeTable {
    /// Engine-owned structural key arena and hash buckets.
    pub index: RetainedKeyIndex<Position, ShapeWord>,
    /// Assigned equivalence class for each position in the current file's own tree.
    pub classes: Vec<Option<Position>>,
}

/// The indexes the readers of a file build on demand; each is emptied for the next file and keeps its capacity.
#[derive(Debug, Default)]
pub(crate) struct ReadIndexes {
    /// Retained shape-key table reused across files for `expression_shape` reads.
    pub shapes: ShapeTable,
    /// Byte offsets where each line of the current file starts, reused across files.
    pub line_starts: Vec<Offset>,
}
