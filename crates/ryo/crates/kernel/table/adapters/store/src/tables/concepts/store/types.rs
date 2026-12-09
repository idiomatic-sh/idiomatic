//! Worker-local store holding its pool share guard and worker room.

use crate::column_pool::interface::ColumnPool;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use std::marker::PhantomData;
use std::rc::Rc;

/// A worker's tables (`!Send`): holds its pool share guard so dropping the store restores the share.
#[derive(Debug)]
pub struct Store<P: ColumnPool, I> {
    /// Column pool shared by tables created on this worker.
    pool: P,
    /// Measuring adapter recording worker store points.
    instruments: I,
    /// Shared worker-local scratch, schema interner, and piece postings.
    room: Rc<WorkerRoom>,
    /// Active pool share guard restored when this store drops.
    _share: P::Share,
    /// Marker preventing `Store` from crossing threads.
    _not_send: PhantomData<Rc<()>>,
}

impl<P: ColumnPool, I> Store<P, I> {
    /// Creates a worker-local `Store` holding its pool share guard and room.
    #[must_use = "discarding the store drops its pool share guard"]
    pub(crate) const fn from_parts(
        pool: P,
        instruments: I,
        room: Rc<WorkerRoom>,
        share: P::Share,
    ) -> Self {
        Self {
            pool,
            instruments,
            room,
            _share: share,
            _not_send: PhantomData,
        }
    }

    /// Borrows the column pool.
    pub(crate) const fn pool(&self) -> &P {
        &self.pool
    }

    /// Borrows the measuring adapter.
    pub(crate) const fn instruments(&self) -> &I {
        &self.instruments
    }

    /// Borrows the worker room.
    pub(crate) const fn room(&self) -> &Rc<WorkerRoom> {
        &self.room
    }
}
