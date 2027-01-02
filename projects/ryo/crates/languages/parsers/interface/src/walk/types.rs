//! Pure data definitions for strictly iterative flat preorder traversal.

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
