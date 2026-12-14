//! Data for assigning grammar roles across a written file.

use crate::domain::syntax::types::TokenBitWord;
use ryo_language::FileTree;

/// Borrowed input to the grammar rules for one element. No worker state is copied.
pub(crate) struct WrittenFieldTree<'a, I> {
    /// Completed file tree structure.
    pub(crate) tree: &'a FileTree<I>,
    /// Position of the element being classified.
    pub(crate) at: ryo_language::Position,
    /// Bitset distinguishing token leaves from nodes (including `ERROR` nodes).
    pub(crate) token_bits: &'a [TokenBitWord],
}
