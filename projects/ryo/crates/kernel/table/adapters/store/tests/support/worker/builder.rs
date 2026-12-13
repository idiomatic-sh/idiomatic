//! Test and replay wiring for worker stores with a selectable pool.
use instrumentation::Instruments;
use ryo_store::column_pool::interface::ColumnPool;
use ryo_store::tables::concepts::answer_rows::service::AnswerService;
use ryo_store::tables::concepts::distinct::service::DistinctService;
use ryo_store::tables::concepts::kept_indexes::service::IndexService;
use ryo_store::tables::concepts::packed_table::service::ReceiveService;
use ryo_store::tables::concepts::packed_words::service::WordEncoder;
use ryo_store::tables::concepts::population::service::PopulationService;
use ryo_store::tables::concepts::prepared_shape::service::ShapeService;
use ryo_store::tables::concepts::store::service::PackService;
use ryo_store::tables::concepts::store::types::StoreParts;
use ryo_store::tables::concepts::stores::interface::WorkerBuilder;
use ryo_store::tables::concepts::stores::types::WorkerLease;
use ryo_store::tables::concepts::worker_column::service::ColumnService;
use ryo_store::tables::concepts::worker_room::service::RoomService;
use ryo_store::tables::concepts::worker_room::types::WorkerRoom;
use ryo_store::tables::concepts::worker_table::service::TableService;
use ryo_store::tables::concepts::worker_writer::service::WriterService;
use ryo_store::tables::service::StoreService;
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
type Stores<P, I> = ryo_store::tables::concepts::stores::types::Stores<P, I, TableWorker<I>>;

/// Open a test factory with the requested pool and instrumentation.
pub(crate) fn stores<P, I>(pool: P, kit: I) -> Stores<P, I>
where
    P: ColumnPool,
    I: Instruments,
{
    Stores::new(pool, kit.clone(), TableWorker { kit })
}
