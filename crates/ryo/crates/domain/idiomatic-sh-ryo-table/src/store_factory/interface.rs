//! Worker-local store construction.

use super::types::WorkerShare;
use crate::tables::interface::Tables;

/// Opens one store per worker. A service is handed it at `new` and opens each worker's store in that worker's
/// scratch; implemented by outbound/store (`Stores`), a test hands a fixture factory.
pub trait StoreFactory: Sync {
    /// The store a worker opens; no `Send`: a store never leaves its worker.
    type Store: Tables;
    /// Opens a worker's store, once per job per worker, on that worker's thread.
    fn worker(&self, share: WorkerShare) -> Self::Store;
}
