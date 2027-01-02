//! Flat preorder slice access and traversal contracts for linear-array syntax-tree adapters.

use super::types::{PreorderNodeCount, PreorderNodeEntry, PreorderNodeIndex};
use crate::connection::errors::WalkError;
use crate::walk::concepts::syntax_tree::schema::NodeFacts;

/// Read-only flat preorder AST slice view driven by [`FlatPreorderServicePort`].
pub trait SliceTreeServicePort {
    /// Opaque zero-copy node handle emitted to `PreorderVisitorServicePort`.
    type Node: Copy + Eq;

    /// Total number of flat preorder nodes in this file.
    fn node_count(&self) -> PreorderNodeCount;

    /// Inspect kind, leaf status, and exclusive subtree end at `index`.
    fn flat_entry(&self, index: PreorderNodeIndex) -> PreorderNodeEntry;

    /// Convert validated preorder `index` into `Self::Node`.
    ///
    /// # Errors
    /// Propagates index encoding overflow.
    fn make_node(&self, index: PreorderNodeIndex) -> Result<Self::Node, WalkError>;

    /// Materialize full `NodeFacts` for `node`.
    fn flat_node_facts(&self, node: Self::Node) -> NodeFacts;
}

/// Measured bound linear-array preorder traversal obeying `NodeInterest` and `WalkDecision`.
pub trait FlatPreorderServicePort {
    /// Associated slice-backed tree contract walked by this bound service.
    type Tree: SliceTreeServicePort + ?Sized;

    /// Walk every reachable node in the bound tree in preorder with balanced `leave` callbacks.
    ///
    /// # Errors
    /// Propagates visitor or node-index conversion failures immediately.
    fn walk(&mut self) -> Result<(), WalkError>;
}
