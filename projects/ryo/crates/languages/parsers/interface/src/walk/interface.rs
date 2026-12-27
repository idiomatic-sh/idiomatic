//! Visitor callback contract for strictly iterative flat preorder traversal.

use super::types::{WalkControl, WalkInterest};
use crate::tree::schema::NodeIndex;
use crate::tree::types::FlatNode;

/// Consumer-supplied preorder callback driven iteratively by [`super::types::FlatPreorderWalk`].
pub trait FlatVisitorServicePort<K, F> {
    /// Error type propagated to abort traversal immediately.
    type Error;

    /// Classify traversal interest for `kind` before invoking `enter` or `visit_leaf`.
    fn interest(&self, kind: K) -> WalkInterest;

    /// Visit a non-leaf node in preorder and decide whether to descend into its children.
    ///
    /// Returning `Ok(WalkControl::Descend)` schedules a balanced [`Self::leave`] callback once all
    /// descendants finish without error. Returning `Ok(WalkControl::SkipSubtree)` skips descendants
    /// in O(1) without calling [`Self::leave`]. Returning `Err(_)` aborts traversal immediately
    /// without invoking [`Self::leave`] for this node or any open ancestors.
    ///
    /// # Errors
    /// Propagates visitor failure to abort traversal immediately.
    fn enter(&mut self, index: NodeIndex, node: FlatNode<K, F>)
    -> Result<WalkControl, Self::Error>;

    /// Fast-path callback for non-leaf ancestor nodes when `interest` returned [`WalkInterest::AncestorsOnly`].
    ///
    /// Follows the exact same [`WalkControl`] and error-abort [`Self::leave`] contract as [`Self::enter`]:
    /// [`Self::leave`] is called if and only if this method returns `Ok(WalkControl::Descend)` and
    /// traversal completes its subtree without aborting.
    ///
    /// # Errors
    /// Propagates visitor failure to abort traversal immediately.
    fn enter_ancestor(&mut self, index: NodeIndex, kind: K) -> Result<WalkControl, Self::Error>;

    /// Fast-path callback for leaf nodes when `interest` returned [`WalkInterest::Visit`].
    ///
    /// # Errors
    /// Propagates visitor failure to abort traversal immediately.
    fn visit_leaf(&mut self, index: NodeIndex, node: FlatNode<K, F>) -> Result<(), Self::Error>;

    /// Post-order notification invoked after finishing all descendants of a branch whose
    /// [`Self::enter`] or [`Self::enter_ancestor`] returned `Ok(WalkControl::Descend)`.
    ///
    /// Not invoked when a branch returns `Ok(WalkControl::SkipSubtree)` or when traversal aborts
    /// early due to a visitor or tree-invariant error.
    fn leave(&mut self, index: NodeIndex);
}
