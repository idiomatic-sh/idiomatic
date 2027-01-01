//! Consumer-supplied preorder callback contract for flat preorder tree traversal.

use crate::tree::schema::NodeIndex;
use crate::tree::types::FlatNode;
use crate::walk::types::{Control, Interest};

/// Consumer-supplied preorder callback driven iteratively by [`crate::walk::interface::WalkServicePort`].
pub trait VisitorServicePort<K, F> {
    /// Error type propagated to abort traversal immediately.
    type Error;

    /// Classify traversal interest for `kind` before invoking `enter` or `visit_leaf`.
    fn interest(&self, kind: K) -> Interest;

    /// Visit a non-leaf node in preorder and decide whether to descend into its children.
    ///
    /// # Errors
    /// Propagates visitor failure to abort traversal immediately.
    fn enter(&mut self, index: NodeIndex, node: FlatNode<K, F>) -> Result<Control, Self::Error>;

    /// Fast-path callback for non-leaf ancestor nodes when `interest` returned [`Interest::AncestorsOnly`].
    ///
    /// # Errors
    /// Propagates visitor failure to abort traversal immediately.
    fn enter_ancestor(&mut self, index: NodeIndex, kind: K) -> Result<Control, Self::Error>;

    /// Fast-path callback for leaf nodes when `interest` returned [`Interest::Visit`].
    ///
    /// # Errors
    /// Propagates visitor failure to abort traversal immediately.
    fn visit_leaf(&mut self, index: NodeIndex, node: FlatNode<K, F>) -> Result<(), Self::Error>;

    /// Post-order notification invoked after finishing all descendants of a branch whose
    /// [`Self::enter`] or [`Self::enter_ancestor`] returned `Ok(Control::Descend)`.
    fn leave(&mut self, index: NodeIndex);
}
