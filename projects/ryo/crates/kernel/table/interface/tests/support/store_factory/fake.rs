//! Opens independent worker-local table stores.
use super::super::stored_read::fake::CountingPacked;
use super::super::tables::fake::CountingStore;
use crate::subject::stored_read::interface::StoredReadServicePort;
use crate::subject::{tables::interface::TablesServicePort, tables::types::WorkerShare};
/// Opens an independent fixture on the caller's worker.
pub(crate) struct Factory;
impl TablesServicePort for Factory {
    type Store = CountingStore;
    fn packed<'a>(&self, packed: &'a CountingPacked) -> impl StoredReadServicePort + 'a + use<'a>
    where
        Self: 'a,
    {
        packed.clone()
    }
    fn worker(&self, _share: WorkerShare) -> CountingStore {
        CountingStore::default()
    }
}
