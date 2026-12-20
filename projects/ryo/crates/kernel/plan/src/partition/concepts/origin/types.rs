//! Data types for backward node-origin tracing.

use crate::partition::types::NodeDemand;
use ryo_operators::steps::types::StepNumber;
use ryo_table::table::schema::ColumnNumber;

/// Bounded recursion depth when tracing a node column's file-local origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OriginDepth(pub u32);

/// Active `(step, column)` entry tracked on the recursion stack to prevent cycles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OriginKey {
    /// Step currently being traced.
    pub step: StepNumber,
    /// Column ordinal currently being traced.
    pub column: ColumnNumber,
}

/// Hierarchical orientation of a tree axis direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisOrientation {
    /// Walks upward toward ancestors or parents.
    Ancestor,
    /// Walks downward toward descendants or children.
    Descendant,
}

/// Collection of [`NodeDemand`] parts to be deduplicated and unioned.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NodeDemands(pub Vec<NodeDemand>);
