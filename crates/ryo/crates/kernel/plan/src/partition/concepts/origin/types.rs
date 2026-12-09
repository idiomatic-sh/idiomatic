//! Data types for backward node-origin tracing.

/// Bounded recursion depth when tracing a node column's file-local origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OriginDepth(pub u32);

/// Hierarchical orientation of a tree axis direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AxisOrientation {
    /// Walks upward toward ancestors or parents.
    Ancestor,
    /// Walks downward toward descendants or children.
    Descendant,
}
