//! `StoreFactory` implementation and constructors for `Stores`.

use super::types::{Stores, StoresStorage, wrap_stores};
use crate::column_pool::interface::ColumnPool;
use crate::tables::concepts::store::types::Store;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::types::StorePoint;
use instrumentation::Instruments;
use ryo_table::{StoreFactory, WorkerShare};
use std::rc::Rc;

impl<P, I> Stores<P, I> {
    /// Builds the run's store factory from the injected column pool and measuring adapter.
    #[must_use = "discarding the store factory drops its column pool handle"]
    pub const fn new(pool: P, instruments: I) -> Stores<P, I>
    where
        P: ColumnPool,
        I: Instruments,
    {
        wrap_stores(StoresStorage { pool, instruments })
    }

    /// Borrows the injected column pool.
    pub(crate) fn pool(&self) -> &P {
        &self.as_ref().pool
    }

    /// Borrows the injected measuring adapter.
    pub(crate) fn instruments(&self) -> &I {
        &self.as_ref().instruments
    }
}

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
