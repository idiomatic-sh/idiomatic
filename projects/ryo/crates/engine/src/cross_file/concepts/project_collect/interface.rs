//! Closed project collection contract.
use super::types::ActivePopulation;
use super::types::ClosedCollectRequest;
use crate::cross_file::types::ClosedPopulations;
use crate::scan::errors::FileRefusal;
use instrumentation::Instruments;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Selected collection policy and per-store bindings.
pub trait ProjectCollectServicePort: Send + Sync {
    /// Measurement adapter of the collector.
    type Kit: Instruments;
    /// Borrow the observer for collection measurements.
    fn observer(&self) -> &Self::Kit;
    /// Bind the coordinator store and project observation source.
    type Session<'a, S, O>: From<(&'a Self, (&'a mut S, &'a O))> + CollectSessionServicePort<S>
    where
        Self: 'a,
        S: Tables + 'a,
        O: FileProject + 'a;
}
/// Collect a single request against the bound store and project.
pub trait CollectSessionServicePort<S: Tables> {
    /// Collects a closed project population on a cache miss or stale hit, promotes fresh hits to
    /// MRU, and inserts only `Ok` results into `retained` (refusals are never cached).
    ///
    /// Returns a shared handle to the collected population so the active `cross_file` run remains
    /// insulated from subsequent cross-run cache evictions.
    ///
    /// # Errors
    ///
    /// Returns [`FileRefusal`] when closed collection fails; nothing is inserted into `retained`.

    fn ensure_closed_population(
        self,
        req: &ClosedCollectRequest<'_, S>,
        retained: &mut ClosedPopulations<S::Packed>,
    ) -> Result<ActivePopulation<S::Packed>, FileRefusal>;
}
