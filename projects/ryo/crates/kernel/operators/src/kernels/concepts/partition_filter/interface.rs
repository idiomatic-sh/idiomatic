//! Restrict the input rows of a closed partitioned subgraph.
use crate::kernels::concepts::partition_binding::schema::PartitionEntry;
use crate::operands::types::NullKeyPolicy;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::types::NodeTable;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Gather only requested partition keys while preserving source row order.
pub trait PartitionFilterServicePort<S: Tables> {
    /// Return an absent table when the source is too small or the keys are too broad to restrict.
    ///
    /// # Errors
    /// Returns a missing boundary input or the storage error raised while gathering rows.
    fn restrict_source(
        &mut self,
        entry: &PartitionEntry<'_>,
        source: &S::Reader<'_>,
        keys: S::DistinctKeys,
        policy: NullKeyPolicy,
    ) -> Result<NodeTable<S::Table>, OperatorFault>;
}
