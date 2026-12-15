//! Restrict the input rows of a closed partitioned subgraph.
use super::schema::PartitionEntry;
use crate::kernels::concepts::keyed::schema::NullKeyPolicy;
use crate::operator_catalog::errors::OperatorFault;
use crate::run::types::{FileBuffers, NodeTable};
use ryo_table::table_read::interface::TableReadServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Gather only requested partition keys while preserving source row order.
pub(crate) trait SubgraphServicePort {
    /// Return an absent table when the source is too small or the keys are too broad to restrict.
    fn restrict_source<S>(
        &self,
        buffers: &mut FileBuffers<S>,
        entry: &PartitionEntry<'_>,
        source: &impl TableReadServicePort,
        keys: S::DistinctKeys,
        policy: NullKeyPolicy,
    ) -> Result<NodeTable<S::Table>, OperatorFault>
    where
        S: Tables;
}
