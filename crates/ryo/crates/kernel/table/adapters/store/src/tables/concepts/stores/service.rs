//! `StoreFactory` implementation for `Stores`.

use super::types::Stores;
use crate::column_pool::interface::ColumnPool;
use crate::tables::concepts::store::types::Store;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::types::StorePoint;
use instrumentation::Instruments;
use ryo_table::{StoreFactory, WorkerShare};
use std::rc::Rc;

impl<P: ColumnPool, I: Instruments> StoreFactory for Stores<P, I> {
    type Store = Store<P, I>;

    fn worker(&self, share: WorkerShare) -> Store<P, I> {
        let start = self.instruments().enter(StorePoint::FactoryWorker.into());
        let guard = self.pool().share(share);
        let store = Store::from_parts(
            self.pool().clone(),
            self.instruments().clone(),
            Rc::new(WorkerRoom::default()),
            guard,
        );
        self.instruments().leave(start, &[]);
        store
    }
}
