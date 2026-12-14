//! Data for assigning grammar roles across a written file.

use ryo_language::FileTree;

/// One 64-element bitmask word recording which written `FileTree` elements are token leaves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TokenBitWord(pub(crate) u64);

/// Adapter exposing a written `FileTree` plus `token_bits` as a `FieldTree` for in-place role
/// classification.
pub(crate) struct WrittenFieldTree<'a, I> {
    /// Completed file tree structure.
    pub(crate) tree: &'a FileTree<I>,
    /// Bitset distinguishing token leaves from nodes (including `ERROR` nodes).
    pub(crate) token_bits: &'a [TokenBitWord],
}

/// Assigns grammar roles across a single written file.
#[derive(Debug)]
pub(crate) struct FieldClassifier<I, F> {
    /// The field service that binds grammar roles to labels.
    pub(super) fields: F,
    /// Instruments bound at provider construction.
    pub(crate) instruments: I,
}
