//! Backward node-origin tracing and native child-extent recognition for crossing bounds.

use crate::expansion::types::Steps;
use crate::partition::concepts::columns::types::Locality;
use crate::partition::types::NodeDemand;
use ryo_operators::StepNumber;
use ryo_table::table::schema::ColumnNumber;

/// Backward node-origin tracing and native child-extent recognition for crossing bounds.
pub(crate) trait OriginServicePort: Send + Sync {
    /// Trace the requested column back through joins, projections and axes.
    fn node_origin(
        &self,
        steps: &Steps,
        local: &[Locality],
        step: StepNumber,
        col: ColumnNumber,
    ) -> Option<NodeDemand>;
}
