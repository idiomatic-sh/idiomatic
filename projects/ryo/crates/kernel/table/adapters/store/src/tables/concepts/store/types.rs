//! Worker-local store holding its pool share guard and constructed sub-concept services.

use crate::column_pool::interface::ColumnPool;
use crate::tables::concepts::answer_rows::service::AnswerService;
use crate::tables::concepts::distinct::service::DistinctService;
use crate::tables::concepts::packed_table::service::ReceiveService;
use crate::tables::concepts::population::service::PopulationService;
use crate::tables::concepts::prepared_shape::service::ShapeService;
use crate::tables::concepts::worker_room::service::RoomService;
use crate::tables::concepts::worker_table::service::TableService;
use crate::tables::concepts::worker_table::types::WorkerContext;
use crate::tables::concepts::worker_writer::service::WriterService;
use crate::tables::constants::{
    DEBUG_FIELD_CONTEXT, DEBUG_FIELD_DISTINCT, DEBUG_FIELD_PACKS, DEBUG_FIELD_TABLES,
    DEBUG_FIELD_WRITERS, DEBUG_STORE,
};
use std::marker::PhantomData;
use std::rc::Rc;

/// Encodes worker tables into immutable sendable `PackedTable` blocks.
#[derive(Debug)]
pub(crate) struct PackService<I> {
    /// Translate file-local symbol columns for the packed worker result.
    pub(super) translator: ryo_table::table::service::WordTranslator<I>,
    /// Encoder for borrowed columns.
    pub(super) encoder: crate::tables::concepts::packed_words::service::WordEncoder<I>,
    /// Worker room service interning schemas and canonical empty packed blocks.
    pub(super) rooms: Rc<RoomService<I>>,
    /// Population service materializing multi-piece populations on pack.
    pub(super) population: Rc<PopulationService<I>>,
}

/// A worker's tables (`!Send`): holds its pool share guard so dropping the store restores the share.
pub struct Store<P: ColumnPool, I> {
    /// Shared worker context holding pool, instruments, room, index, column, and population services once.
    pub(super) context: Rc<WorkerContext<P, I>>,
    /// Row deduplication and distinct-key service.
    pub(super) distinct: DistinctService<P, I>,
    /// Table writer, filler, and fill-validation service.
    pub(super) writers: WriterService<P, I>,
    /// Table handle constructor service.
    pub(super) tables: TableService<P, I>,
    /// Table packing service converting worker tables into sendable `PackedTable`s.
    pub(super) packs: PackService<I>,
    /// Prepare worker-local handles retaining the supplied schema.
    pub(super) shapes: ShapeService<I>,
    /// Open the worker’s answer writer with space for located rows.
    pub(super) answers: AnswerService<I>,
    /// Apply file and word maps while receiving a packed block.
    pub(super) receiver: ReceiveService<I>,
    /// Active pool share guard restored when this store drops.
    pub(super) _share: P::Share,
    /// Marker preventing `Store` from crossing threads.
    pub(super) _not_send: PhantomData<Rc<()>>,
}

impl<P: ColumnPool + core::fmt::Debug, I: core::fmt::Debug> core::fmt::Debug for Store<P, I> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct(DEBUG_STORE)
            .field(DEBUG_FIELD_CONTEXT, &self.context)
            .field(DEBUG_FIELD_DISTINCT, &self.distinct)
            .field(DEBUG_FIELD_WRITERS, &self.writers)
            .field(DEBUG_FIELD_TABLES, &self.tables)
            .field(DEBUG_FIELD_PACKS, &self.packs)
            .finish_non_exhaustive()
    }
}
