//! The `tables` contract.

use crate::pack_tables::interface::PackTablesServicePort;
use crate::stored_read::interface::StoredReadServicePort;
use crate::tables::types::WorkerShare;
use crate::worker_tables::interface::WorkerTablesServicePort;
/// Open one worker-local store on its worker thread.
pub trait TablesServicePort: Sync {
    /// The store a worker opens; no `Send`: a store never leaves its worker.
    type Store: WorkerTablesServicePort;
    /// Opens a worker's store, once per job per worker, on that worker's thread.
    fn worker(&self, share: WorkerShare) -> Self::Store;
    /// Read a carried block in place on any thread without opening a worker store.
    fn packed<'a>(
        &self,
        packed: &'a <Self::Store as PackTablesServicePort>::Packed,
    ) -> impl StoredReadServicePort + 'a + use<'a, Self>
    where
        Self: 'a;
}
