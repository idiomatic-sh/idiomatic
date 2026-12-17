//! The `joined` contract.

use super::types::ShardPaths;
use crate::cross_file::concepts::population::types::CollectedPopulation;
use crate::scan::errors::FileRefusal;
use ryo_operators::run::interface::RunServicePort;

use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Operations available to the cross-file coordinator.
pub trait JoinedServicePort: Send + Sync {
    /// Re-numbers a packed closed project relation into the active worker's file and word numbering
    /// and wraps it as a store-backed `S::Table`.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal`] if interning a project path exceeds `u32::MAX`.
    fn materialize_project_table<S>(
        &self,
        relation: Relation,
        collected: &CollectedPopulation<S::Packed>,
        packed: &S::Packed,
        shard_paths: &mut ShardPaths<'_>,
        words: &mut Dictionary,
        buffers: &mut impl RunServicePort<S>,
    ) -> Result<S::Table, FileRefusal>
    where
        S: Tables;
}
