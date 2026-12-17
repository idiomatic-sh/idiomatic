//! Backward node-origin tracing and native child-extent recognition for crossing bounds.

use crate::expansion::types::Steps;
use crate::partition::concepts::columns::types::Locality;
use crate::partition::concepts::origin::types::AxisOrientation;
use crate::partition::types::NodeDemand;
use ryo_operators::operands::types::Direction;
use ryo_operators::steps::types::StepNumber;
use ryo_relations::catalog::types::NodeExtent;
use ryo_table::table::schema::ColumnNumber;

/// Backward node-origin tracing and native child-extent recognition for crossing bounds.
pub trait OriginServicePort: Send + Sync {
    /// Return the native child extent when `source` is a catalog node-table `(parent, child)` base.
    fn native_child_extent(
        &self,
        steps: &Steps,
        source: StepNumber,
    ) -> Result<NodeExtent, UnresolvedOrigin>;
    /// Map an axis direction to its hierarchical orientation when ancestor or descendant.
    fn axis_orientation(&self, direction: Direction) -> Result<AxisOrientation, UnresolvedOrigin>;
    /// Deduplicate and normalize a union of [`NodeDemand`] parts.
    fn union_demands(&self, parts: Vec<NodeDemand>) -> NodeDemand;

    /// Trace the requested column back through joins, projections and axes.
    fn node_origin(
        &self,
        steps: &Steps,
        local: &[Locality],
        step: StepNumber,
        col: ColumnNumber,
    ) -> Option<NodeDemand>;
}

/// The requested origin fact could not be established.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnresolvedOrigin;
