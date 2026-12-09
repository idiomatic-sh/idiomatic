//! Worker-local store holding its pool share guard and constructed sub-concept services.

use crate::column_pool::interface::ColumnPool;
use crate::tables::concepts::distinct::service::DistinctService;
use crate::tables::concepts::population::service::PopulationService;
use crate::tables::concepts::worker_room::service::RoomService;
use crate::tables::concepts::worker_table::service::TableService;
use crate::tables::concepts::worker_table::types::WorkerContext;
use crate::tables::concepts::worker_writer::service::WriterService;
use crate::tables::constants::{
    DEBUG_FIELD_CONTEXT, DEBUG_FIELD_DISTINCT, DEBUG_FIELD_PACKS, DEBUG_FIELD_TABLES,
    DEBUG_FIELD_WRITERS, DEBUG_STORE_STORAGE,
};
use std::marker::PhantomData;
use std::rc::Rc;

/// Internal collaborator storage of `PackService`.
#[derive(Debug)]
pub(super) struct PackServiceStorage<I> {
    /// Worker room service interning schemas and canonical empty packed blocks.
    pub rooms: Rc<RoomService<I>>,
    /// Population service materializing multi-piece populations on pack.
    pub population: Rc<PopulationService<I>>,
}

/// Encodes worker tables into immutable sendable `PackedTable` blocks.
#[derive(Debug)]
pub(crate) struct PackService<I>(PackServiceStorage<I>);

impl<I> From<PackServiceStorage<I>> for PackService<I> {
    fn from(storage: PackServiceStorage<I>) -> Self {
        Self(storage)
    }
}

impl<I> AsRef<PackServiceStorage<I>> for PackService<I> {
    fn as_ref(&self) -> &PackServiceStorage<I> {
        &self.0
    }
}

/// Internal storage of a worker-local `Store`.
pub(super) struct StoreStorage<P: ColumnPool, I> {
    /// Shared worker context holding pool, instruments, room, index, column, and population services once.
    pub context: Rc<WorkerContext<P, I>>,
    /// Row deduplication and distinct-key service.
    pub distinct: DistinctService<P, I>,
    /// Table writer, filler, and fill-validation service.
    pub writers: WriterService<P, I>,
    /// Table handle constructor service.
    pub tables: TableService<P, I>,
    /// Table packing service converting worker tables into sendable `PackedTable`s.
    pub packs: PackService<I>,
    /// Active pool share guard restored when this store drops.
    pub _share: P::Share,
    /// Marker preventing `Store` from crossing threads.
    pub _not_send: PhantomData<Rc<()>>,
}

impl<P: ColumnPool + core::fmt::Debug, I: core::fmt::Debug> core::fmt::Debug
    for StoreStorage<P, I>
{
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct(DEBUG_STORE_STORAGE)
            .field(DEBUG_FIELD_CONTEXT, &self.context)
            .field(DEBUG_FIELD_DISTINCT, &self.distinct)
            .field(DEBUG_FIELD_WRITERS, &self.writers)
            .field(DEBUG_FIELD_TABLES, &self.tables)
            .field(DEBUG_FIELD_PACKS, &self.packs)
            .finish_non_exhaustive()
    }
}

/// A worker's tables (`!Send`): holds its pool share guard so dropping the store restores the share.
#[derive(Debug)]
pub struct Store<P: ColumnPool, I>(StoreStorage<P, I>);

impl<P: ColumnPool, I> From<StoreStorage<P, I>> for Store<P, I> {
    fn from(storage: StoreStorage<P, I>) -> Self {
        Self(storage)
    }
}

impl<P: ColumnPool, I> AsRef<StoreStorage<P, I>> for Store<P, I> {
    fn as_ref(&self) -> &StoreStorage<P, I> {
        &self.0
    }
}
