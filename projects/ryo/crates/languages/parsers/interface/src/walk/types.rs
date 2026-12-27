//! Pure data definitions for strictly iterative flat preorder traversal.

use crate::tree::schema::NodeIndex;
use crate::tree::types::{FlatTree, NodeCount};

/// Pre-entry interest classification returned by [`super::interface::FlatVisitorServicePort::interest`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WalkInterest {
    /// Skip this node and its entire subtree immediately in O(1).
    SkipSubtree,
    /// Do not invoke callbacks for this node, but descend into its children if non-leaf.
    DescendOnly,
    /// Skip leaves; for branches invoke `enter_ancestor`, with balanced `leave` only when returning
    /// [`WalkControl::Descend`] and completing without error.
    AncestorsOnly,
    /// Visit leaves via `visit_leaf` and branches via `enter`, with balanced `leave` only when
    /// returning [`WalkControl::Descend`] and completing without error.
    Visit,
}

/// Traversal decision returned after entering a branch node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WalkControl {
    /// Descend into direct child productions in preorder, invoking `leave` after all descendants
    /// complete without error.
    Descend,
    /// Skip all descendants of this branch node in O(1); does not invoke `leave` for this node.
    SkipSubtree,
}

/// Whether popping an active ancestor frame invokes `visitor.leave`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LeaveDispatch {
    /// Invoke `visitor.leave(index)` when this ancestor's subtree finishes.
    Notify,
    /// Enforce child subtree-containment bounds only without invoking `visitor.leave`.
    Silent,
}

/// Active ancestor awaiting subtree completion when preorder index reaches `end`.
#[derive(Clone, Copy)]
pub(super) struct PendingLeave {
    /// Exclusive preorder subtree-end count at which this ancestor finishes.
    pub(super) end: NodeCount,
    /// Compact exclusive preorder `subtree_end` index for error diagnostics.
    pub(super) end_index: NodeIndex,
    /// Preorder node index passed to `visitor.leave` when `dispatch == LeaveDispatch::Notify`.
    pub(super) index: NodeIndex,
    /// Whether completing this ancestor emits `visitor.leave`.
    pub(super) dispatch: LeaveDispatch,
}

/// Strictly iterative, zero-recursion preorder walker bound to a [`FlatTree`] and visitor.
#[derive(Debug)]
pub struct FlatPreorderWalk<'a, K, F, V> {
    /// Borrowed flat preorder AST.
    pub(super) tree: FlatTree<'a, K, F>,
    /// Consumer-supplied preorder visitor.
    pub(super) visitor: &'a mut V,
}
