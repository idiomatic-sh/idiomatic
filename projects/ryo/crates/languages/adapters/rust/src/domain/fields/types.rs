//! Data for assigning grammar roles across a written file.

use ryo_language::FileTree;

/// One 64-element bitmask word recording which written `FileTree` elements are token leaves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TokenBitWord(pub(crate) u64);

/// Borrowed input to the grammar rules for one element. No worker state is copied.
pub(crate) struct WrittenFieldTree<'a, I> {
    /// Completed file tree structure.
    pub(crate) tree: &'a FileTree<I>,
    /// Parent of the element being classified.
    pub(crate) parent: ryo_language::Position,
    /// Bitset distinguishing token leaves from nodes (including `ERROR` nodes).
    pub(crate) token_bits: &'a [TokenBitWord],
}
