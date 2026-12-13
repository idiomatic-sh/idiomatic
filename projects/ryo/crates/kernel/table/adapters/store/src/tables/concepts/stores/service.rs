//! `StoreFactory` implementation and constructors for `Stores`.

use super::types::Stores;
use crate::column_pool::interface::ColumnPool;
use crate::tables::composition::Store;

use crate::tables::types::StorePoint;
use instrumentation::Instruments;
use ryo_table::{StoreFactory, WorkerShare};

impl<P, I> Stores<P, I> {
    /// Builds the run's store factory from the injected column pool and measuring adapter.
    #[must_use = "discarding the store factory drops its column pool handle"]
    pub const fn new(pool: P, instruments: I) -> Stores<P, I>
    where
        P: ColumnPool,
        I: Instruments,
    {
        Self { pool, instruments }
    }

    /// Borrows the injected column pool.
    pub(crate) fn pool(&self) -> &P {
        &self.pool
    }

    /// Borrows the injected measuring adapter.
    pub(crate) fn instruments(&self) -> &I {
        &self.instruments
    }
}

impl<P: ColumnPool, I: Instruments> StoreFactory for Stores<P, I> {
    type Store = Store<P, I>;

    fn worker(&self, share: WorkerShare) -> Store<P, I> {
        let start = self.instruments().enter(StorePoint::FactoryWorker.into());
        let guard = self.pool().share(share);
        let worker_pool = self.pool().for_share(&guard);
        let store =
            crate::tables::composition::worker(worker_pool, self.instruments().clone(), guard);
        self.instruments().leave(start, &[]);
        store
    }
}
