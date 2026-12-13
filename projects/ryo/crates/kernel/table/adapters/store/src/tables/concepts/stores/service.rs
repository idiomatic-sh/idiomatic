//! `StoreFactory` implementation and constructors for `Stores`.

use super::interface::WorkerBuilder;
use super::types::{Stores, WorkerLease};
use crate::column_pool::interface::ColumnPool;

use crate::tables::types::StorePoint;
use instrumentation::Instruments;
use ryo_table::{StoreFactory, WorkerShare};

impl<P, I, B> Stores<P, I, B> {
    /// Builds the run's store factory from the column pool, recorder and worker builder.
    #[must_use = "discarding the store factory drops its column pool handle"]
    pub const fn new(pool: P, instruments: I, builder: B) -> Stores<P, I, B>
    where
        P: ColumnPool,
        I: Instruments,
        B: WorkerBuilder<P>,
    {
        Self {
            pool,
            instruments,
            builder,
        }
    }
}

impl<P: ColumnPool, I: Instruments, B: WorkerBuilder<P>> StoreFactory for Stores<P, I, B> {
    type Store = B::Store;

    fn worker(&self, share: WorkerShare) -> Self::Store {
        let start = self.instruments.enter(StorePoint::FactoryWorker.into());
        let share = self.pool.share(share);
        let pool = self.pool.for_share(&share);
        let store = self.builder.build(WorkerLease { pool, share });
        self.instruments.leave(start, &[]);
        store
    }
}
