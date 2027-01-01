//! Pure data definitions for strictly iterative flat preorder traversal.

use crate::tree::schema::NodeIndex;
use crate::tree::types::NodeCount;

/// Pre-entry interest classification returned by [`super::concepts::visitor::interface::VisitorServicePort::interest`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Interest {
    /// Skip this node and its entire subtree immediately in O(1).
    SkipSubtree,
    /// Do not invoke callbacks for this node, but descend into its children if non-leaf.
    DescendOnly,
    /// Skip leaves; for branches invoke `enter_ancestor`, with balanced `leave` only when returning
    /// [`Control::Descend`] and completing without error.
    AncestorsOnly,
    /// Visit leaves via `visit_leaf` and branches via `enter`, with balanced `leave` only when
    /// returning [`Control::Descend`] and completing without error.
    Visit,
}

/// Traversal decision returned after entering a branch node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Control {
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
