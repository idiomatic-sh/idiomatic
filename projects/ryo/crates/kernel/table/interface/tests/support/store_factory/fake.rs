//! Opens independent worker-local table stores.
use super::super::tables::fake::CountingStore;
use crate::subject::{StoreFactory, WorkerShare};
/// Opens an independent fixture on the caller's worker.
pub(crate) struct Factory;
impl StoreFactory for Factory {
    type Store = CountingStore;
    fn worker(&self, _share: WorkerShare) -> CountingStore {
        CountingStore::default()
    }
}
