//! Pure index and entry types for flat preorder AST traversals.

use crate::{Flag, KindBits};

/// Total count of nodes in a flat preorder AST slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PreorderNodeCount(pub usize);

/// Zero-based preorder index into a flat AST node slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PreorderNodeIndex(pub usize);

/// Exclusive preorder end index of one flat AST node's subtree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PreorderSubtreeEnd(pub usize);

/// Minimal per-node metadata needed before deciding whether to materialize `NodeFacts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreorderNodeEntry {
    /// Vocabulary kind code of this production.
    pub kind: KindBits,
    /// Whether this production is guaranteed to have zero child productions.
    pub is_leaf: Flag,
    /// Exclusive preorder end index of this node's subtree.
    pub subtree_end: PreorderSubtreeEnd,
}
