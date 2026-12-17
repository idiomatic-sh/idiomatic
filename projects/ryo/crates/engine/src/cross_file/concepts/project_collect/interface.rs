//! The `project_collect` contract.

use super::types::ClosedCollectRequest;
use crate::cross_file::types::ClosedPopulations;

use crate::cross_file::concepts::population::types::CollectedPopulation;
use crate::scan::errors::FileRefusal;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::sync::Arc;

/// Operations available to the cross-file coordinator.
pub trait ProjectCollectServicePort: Send + Sync {
    /// Collects a closed project population on a cache miss or stale hit, promotes fresh hits to
    /// MRU, and inserts only `Ok` results into `retained` (refusals are never cached).
    ///
    /// Returns a shared handle to the collected population so the active `cross_file` run remains
    /// insulated from subsequent cross-run cache evictions.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal`] when closed collection fails; nothing is inserted into `retained`.
    fn ensure_closed_population<S, O>(
        &self,
        store: &mut S,
        req: &ClosedCollectRequest<'_, S, O>,
        retained: &mut ClosedPopulations<S::Packed>,
    ) -> Result<Arc<CollectedPopulation<S::Packed>>, FileRefusal>
    where
        S: Tables,
        O: FileProject;
}
