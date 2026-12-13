//! Composition contract for opening one worker on its assigned pool share.
use super::types::WorkerLease;
use crate::column_pool::interface::ColumnPool;
use ryo_table::Tables;

/// Bind the run's selected services to a new worker.
pub trait WorkerBuilder<P: ColumnPool>: Clone + Sync {
    /// Worker-local table operations retained for the share's lifetime.
    type Store: Tables;
    /// Transfer the worker pool and its active share into a new store.
    #[must_use = "dropping the worker immediately gives up its pool share"]
    fn build(&self, worker: WorkerLease<P>) -> Self::Store;
}
