//! Read the current frame before committing to a restricted execution.
use crate::kernels::concepts::partition_binding::schema::{PartitionLookup, SlotAvailability};
use crate::prepare::types::PreparedProgram;
use crate::run::types::RunPhase;
use crate::steps::types::PlanNodeId;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::RowCount;

/// Decide whether a partition can execute without evicting a live table.
pub trait PartitionProbeServicePort {
    /// Check physical slots again after the upstream producers are ready.
    fn slots(&self, nodes: &[PlanNodeId]) -> SlotAvailability;
    /// Return the partition boundary when all of its nodes are available.
    fn lookup<'a>(
        &self,
        program: &'a PreparedProgram,
        phase: &RunPhase<'_>,
        target_id: PlanNodeId,
        target_col: ColumnNumber,
        driver_rows: RowCount,
    ) -> PartitionLookup<'a>;
}
