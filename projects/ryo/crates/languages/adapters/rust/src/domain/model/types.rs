//! The types of the `model` concept: plain data, public fields and derives, with no constructor and no inherent impl. What the
//! language's readers work out of a file once, on the first read that asks.

use ryo_language::{Offset, ShapeIndex};

/// The indexes the readers of a file build on demand; each is emptied for the next file and keeps its capacity.
#[derive(Debug, Default)]
pub(crate) struct ReadIndexes {
    /// The structural classes of the file's nodes, built on the first `expression_shape` read.
    pub shapes: ShapeIndex,
    /// Byte offsets where each line of the current file starts, reused across files.
    pub line_starts: Vec<Offset>,
}

/// Builds the line index only when a source location is requested.
#[derive(Debug)]
pub(crate) struct RustLineIndex<'i, I> {
    /// Kit selected when linking the provider.
    pub(crate) instruments: &'i I,
}
