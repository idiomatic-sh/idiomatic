//! Worker-local store holding its pool share guard and constructed sub-concept services.

use crate::column_pool::interface::ColumnPool;
use crate::tables::concepts::distinct::service::DistinctService;
use crate::tables::concepts::kept_indexes::service::IndexService;
use crate::tables::concepts::population::service::PopulationService;
use crate::tables::concepts::worker_column::service::ColumnService;
use crate::tables::concepts::worker_room::service::RoomService;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::concepts::worker_table::service::TableService;
use crate::tables::concepts::worker_writer::service::WriterService;
use instrumentation::Instruments;
use std::marker::PhantomData;
use std::rc::Rc;

/// Encodes worker tables into immutable sendable `PackedTable` blocks.
#[derive(Debug)]
pub(crate) struct PackService<I> {
    /// Worker room service interning schemas and canonical empty packed blocks.
    pub rooms: RoomService<I>,
    /// Population service materializing multi-piece populations on pack.
    pub population: PopulationService<I>,
}

/// A worker's tables (`!Send`): holds its pool share guard so dropping the store restores the share.
#[derive(Debug)]
pub struct Store<P: ColumnPool, I> {
    /// Measuring adapter recording worker store points.
    instruments: I,
    /// Worker room service managing shared scratch, schema interning, and piece postings.
    rooms: RoomService<I>,
    /// Row deduplication and distinct-key service.
    distinct: DistinctService<P, I>,
    /// Table writer, filler, and fill-validation service.
    writers: WriterService<P, I>,
    /// Population assembly, routing, and materialization service.
    population: PopulationService<I>,
    /// Table handle constructor service.
    tables: TableService<P, I>,
    /// Table packing service converting worker tables into sendable `PackedTable`s.
    packs: PackService<I>,
    /// Active pool share guard restored when this store drops.
    _share: P::Share,
    /// Marker preventing `Store` from crossing threads.
    _not_send: PhantomData<Rc<()>>,
}

impl<P: ColumnPool, I> Store<P, I> {
    /// Creates a worker-local `Store` constructing all sub-concept services once from its collaborators.
    #[must_use = "discarding the store drops its pool share guard"]
    pub(crate) fn from_parts(pool: P, instruments: I, room: Rc<WorkerRoom>, share: P::Share) -> Self
    where
        I: Instruments,
    {
        let rooms = RoomService::new(Rc::clone(&room), instruments.clone());
        let columns = ColumnService::new(instruments.clone());
        let indexes = IndexService::new(room, instruments.clone());
        let population = PopulationService::new(rooms.clone(), indexes.clone());
        let tables = TableService::new(pool.clone(), columns, population.clone());
        let distinct = DistinctService::new(
            pool.clone(),
            rooms.clone(),
            population.clone(),
            tables.clone(),
        );
        let writers = WriterService::new(pool, instruments.clone(), indexes, tables.clone());
        let packs = PackService {
            rooms: rooms.clone(),
            population: population.clone(),
        };
        Self {
            instruments,
            rooms,
            distinct,
            writers,
            population,
            tables,
            packs,
            _share: share,
            _not_send: PhantomData,
        }
    }

    /// Borrows the measuring adapter.
    pub(crate) const fn instruments(&self) -> &I {
        &self.instruments
    }

    /// Borrows the worker room service.
    pub(crate) const fn room_service(&self) -> &RoomService<I> {
        &self.rooms
    }

    /// Borrows the row deduplication and distinct-key service.
    pub(crate) const fn distinct_service(&self) -> &DistinctService<P, I> {
        &self.distinct
    }

    /// Borrows the writer, filler, and fill-validation service.
    pub(crate) const fn writer_service(&self) -> &WriterService<P, I> {
        &self.writers
    }

    /// Borrows the population assembly and materialization service.
    pub(crate) const fn population_service(&self) -> &PopulationService<I> {
        &self.population
    }

    /// Borrows the table constructor service.
    pub(crate) const fn table_service(&self) -> &TableService<P, I> {
        &self.tables
    }

    /// Borrows the table packing service.
    pub(crate) const fn pack_service(&self) -> &PackService<I> {
        &self.packs
    }
}
