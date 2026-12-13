//! Test and replay wiring for worker stores with a selectable pool.
use super::subject::column_pool::interface::ColumnPool;
use super::subject::tables::concepts::answer_rows::service::AnswerService;
use super::subject::tables::concepts::distinct::service::DistinctService;
use super::subject::tables::concepts::kept_indexes::service::IndexService;
use super::subject::tables::concepts::packed_table::service::ReceiveService;
use super::subject::tables::concepts::packed_words::service::WordEncoder;
use super::subject::tables::concepts::population::service::PopulationService;
use super::subject::tables::concepts::prepared_shape::service::ShapeService;
use super::subject::tables::concepts::store::service::PackService;
use super::subject::tables::concepts::store::types::StoreParts;
use super::subject::tables::concepts::stores::interface::WorkerBuilder;
use super::subject::tables::concepts::stores::types::WorkerLease;
use super::subject::tables::concepts::worker_column::service::ColumnService;
use super::subject::tables::concepts::worker_room::service::RoomService;
use super::subject::tables::concepts::worker_room::types::WorkerRoom;
use super::subject::tables::concepts::worker_table::service::TableService;
use super::subject::tables::concepts::worker_writer::service::WriterService;
use super::subject::tables::service::StoreService;
use instrumentation::Instruments;
use std::rc::Rc;
/// Population implementation used by this adapter.
type Pieces<I> = PopulationService<I, RoomService<I>, IndexService<I>>;
/// Shared services of one worker.
type Worker<P, I> =
    TableService<P, I, RoomService<I>, IndexService<I>, ColumnService<I>, Pieces<I>>;
/// A worker store bound to the selected column pool and recorder.
type Store<P, I> = StoreService<
    Worker<P, I>,
    I,
    DistinctService<Worker<P, I>, I>,
    WriterService<Worker<P, I>, I>,
    PackService<I, RoomService<I>, Pieces<I>>,
    ShapeService<I>,
    AnswerService<I>,
    ReceiveService<I>,
>;

/// Bind one worker's services with the recorder chosen by the run.
#[derive(Clone, Debug)]
pub(crate) struct TableWorker<I> {
    /// Shared instrumentation for worker-local services.
    kit: I,
}
impl<P: ColumnPool, I: Instruments> WorkerBuilder<P> for TableWorker<I> {
    type Store = Store<P, I>;
    fn build(&self, worker: WorkerLease<P>) -> Self::Store {
        let instruments = self.kit.clone();
        StoreService::new(worker, instruments.clone(), |pool| {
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
            StoreParts {
                distinct: DistinctService::new(
                    Rc::clone(&context),
                    ryo_table::row_key::service::RowGrouping::new(instruments.clone()),
                    instruments.clone(),
                ),
                writers: WriterService::new(Rc::clone(&context), instruments.clone()),
                packs: PackService::new(
                    rooms,
                    population,
                    ryo_table::table::service::WordTranslator::new(instruments.clone()),
                    WordEncoder::new(instruments.clone()),
                    instruments.clone(),
                ),
                shapes: ShapeService::new(instruments.clone()),
                answers: AnswerService::new(instruments.clone()),
                receiver: ReceiveService::new(room, instruments.clone()),
                context,
            }
        })
    }
}

/// Factory used in test and replay workloads.
type Stores<P, I> = super::subject::tables::concepts::stores::types::Stores<P, I, TableWorker<I>>;

/// Open a test factory with the requested pool and instrumentation.
pub(crate) fn stores<P, I>(pool: P, kit: I) -> Stores<P, I>
where
    P: ColumnPool,
    I: Instruments,
{
    Stores::new(pool, kit.clone(), TableWorker { kit })
}
