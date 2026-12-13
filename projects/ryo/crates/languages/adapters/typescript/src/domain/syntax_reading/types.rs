//! Plain data types for `syntax_reading`: the per-file word sink holding a mutable dictionary and scratch buffer.

use crate::domain::model::types::WordBuffer;
use ryo_language::Dictionary;

/// Position inside `WordSink`'s scratch buffer where a composite name began.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NameMark(pub usize);

/// The words of a file the fillers write cells into, and the reusable buffer for names built from parts.
#[derive(Debug)]
pub(crate) struct WordSink<'w, I> {
    /// The file's dictionary layer.
    pub words: &'w mut Dictionary<I>,
    /// Scratch buffer for assembling composite names without reallocating.
    pub built: &'w mut WordBuffer,
}

/// Whole-file numeric literal projection.
#[derive(Clone, Debug)]
pub(crate) struct NumericWriter<I, V, D> {
    /// Worker kit chosen by the provider's caller.
    pub(crate) instruments: I,
    /// Floating point digit comparisons.
    pub(crate) decoded: D,
    /// File coordinates and dictionary cells.
    pub(crate) views: V,
}
