//! Assemble worker-local implementations from the pool and recorder selected at the edge.
use super::concepts::answer_rows::service::AnswerService;
use super::concepts::distinct::service::DistinctService;
use super::concepts::kept_indexes::service::IndexService;
use super::concepts::packed_table::service::ReceiveService;
use super::concepts::population::service::PopulationService;
use super::concepts::prepared_shape::service::ShapeService;
use super::concepts::store::service::PackService;
use super::concepts::store::types::StoreParts;
use super::concepts::worker_column::service::ColumnService;
use super::concepts::worker_room::service::RoomService;
use super::concepts::worker_room::types::WorkerRoom;
use super::concepts::worker_table::service::TableService;
use super::concepts::worker_writer::service::WriterService;
use super::service::StoreService;
use crate::column_pool::interface::ColumnPool;
use instrumentation::Instruments;
use std::rc::Rc;

/// Population implementation used by this adapter.
type Pieces<I> = PopulationService<I, RoomService<I>, IndexService<I>>;
/// Shared services of one worker.
pub(crate) type Worker<P, I> =
    TableService<P, I, RoomService<I>, IndexService<I>, ColumnService<I>, Pieces<I>>;
/// A worker store bound to the selected column pool and recorder.
pub type Store<P, I> = StoreService<
    Worker<P, I>,
    I,
    DistinctService<Worker<P, I>, I>,
    WriterService<Worker<P, I>, I>,
    PackService<I, RoomService<I>, Pieces<I>>,
    ShapeService<I>,
    AnswerService<I>,
    ReceiveService<I>,
>;

/// Bind one worker's state and services for the lifetime of its share.
pub(crate) fn worker<P, I>(pool: P, instruments: I, share: P::Share) -> Store<P, I>
where
    P: ColumnPool,
    I: Instruments,
{
    let room = Rc::new(WorkerRoom::default());
    let rooms = Rc::new(RoomService::new(Rc::clone(&room), instruments.clone()));
    let indexes = Rc::new(IndexService::new(Rc::clone(&room), instruments.clone()));
    let population = Rc::new(PopulationService::new(
        Rc::clone(&rooms),
        Rc::clone(&indexes),
        instruments.clone(),
    ));
    let context = Rc::new(TableService::new(
        pool,
        instruments.clone(),
        Rc::clone(&rooms),
        indexes,
        ColumnService::new(instruments.clone()),
        Rc::clone(&population),
    ));
    let parts = StoreParts {
        distinct: DistinctService::new(Rc::clone(&context), instruments.clone()),
        writers: WriterService::new(Rc::clone(&context), instruments.clone()),
        packs: PackService::new(rooms, population, instruments.clone()),
        shapes: ShapeService::new(instruments.clone()),
        answers: AnswerService::new(instruments.clone()),
        receiver: ReceiveService::new(room, instruments.clone()),
        context,
        _share: share,
    };
    StoreService::new(parts, instruments)
}
