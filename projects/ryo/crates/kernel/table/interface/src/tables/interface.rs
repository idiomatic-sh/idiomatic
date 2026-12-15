//! The `tables` contract.

use crate::tables::types::WorkerShare;
use crate::worker_tables::interface::WorkerTablesServicePort;
/// Open one worker-local store on its worker thread.
pub trait TablesServicePort: Sync {
    /// The store a worker opens; no `Send`: a store never leaves its worker.
    type Store: WorkerTablesServicePort;
    /// Opens a worker's store, once per job per worker, on that worker's thread.
    fn worker(&self, share: WorkerShare) -> Self::Store;
}
