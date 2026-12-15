//! Data types for backward node-origin tracing.

use ryo_operators::StepNumber;
use ryo_table::table::schema::ColumnNumber;

/// Bounded recursion depth when tracing a node column's file-local origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OriginDepth(pub u32);

/// Active `(step, column)` entry tracked on the recursion stack to prevent cycles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OriginKey {
    /// Step currently being traced.
    pub step: StepNumber,
    /// Column ordinal currently being traced.
    pub column: ColumnNumber,
}

/// Hierarchical orientation of a tree axis direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AxisOrientation {
    /// Walks upward toward ancestors or parents.
    Ancestor,
    /// Walks downward toward descendants or children.
    Descendant,
}
