//! Plain data types for direct `FileTree`-backed Rust expression-shape computation.

use crate::domain::syntax::types::TokenBitWord;
use ryo_language::{ByteSlice, FileId, FileTree};

/// Borrowed immutable inputs for direct `FileTree` shape computation.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TreeShapeInput<'a> {
    /// Finished file tree.
    pub tree: &'a FileTree,
    /// Bitset marking token positions in `tree`.
    pub token_bits: &'a [TokenBitWord],
    /// Raw file source bytes.
    pub source: ByteSlice<'a>,
    /// File identifier for emitted rows.
    pub file: FileId,
}

/// Completeness of one bottom-up shape key build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyCompleteness {
    /// Every key word was staged within index limits.
    Whole,
    /// A child lacked a class or the key index hit its growth cap.
    Partial,
}
