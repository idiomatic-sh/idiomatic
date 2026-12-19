//! Unit tests for `StorePoint` conversions and shared test shape helper.
use super::concepts;
use super::concepts::answer_rows::interface::AnswerRowsServicePort;
use super::concepts::distinct::interface::DistinctServicePort;
use super::concepts::kept_indexes::interface::KeptIndexesServicePort;
use super::concepts::packed_population::interface::PackedPopulationServicePort;
use super::concepts::packed_table::interface::PackedTableServicePort;
use super::concepts::packed_table::types::PackedTable;
use super::concepts::packed_words::interface::PackedWordsServicePort;
use super::concepts::prepared_shape::interface::PreparedShapeServicePort;
use super::concepts::prepared_shape::types::PreparedShape;
use super::concepts::store::interface::{ColumnStorage, Operations};
use super::concepts::worker_column::interface::WorkerColumnServicePort;
use super::concepts::worker_reader::interface::WorkerReaderServicePort;
use super::concepts::worker_room::interface::WorkerRoomServicePort;
use super::concepts::worker_table::interface::WorkerTableServicePort;
use super::concepts::worker_table::types::WorkerTable;
use super::concepts::worker_writer::interface::WorkerWriterServicePort;
use super::concepts::{kept_indexes, packed_population, worker_column, worker_room, worker_table};
use super::types::StorePoint;
use instrumentation::{
    Instruments, MeasurementCount, Off, OutcomeName, PointName, count_literal, point_literal,
};
use ryo_table::column_pool::interface::ColumnPoolServicePort;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::fmt::{Debug, Formatter, Result as FmtResult};
use std::ops::Deref;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread::Thread;
#[path = "../../tests/support/store/factory.rs"]
pub(crate) mod graph;

/// Constructs a `Shape` from `(name, kind)` pairs for unit tests.
pub(crate) fn test_shape(columns: &[(&str, CellKind)]) -> Shape {
    Shape::from(
        columns
            .iter()
            .map(|&(name, kind)| ShapeColumn {
                name: name.to_owned().into(),
                kind,
            })
            .collect::<Vec<_>>(),
    )
}

/// Packs `(file, local)` into a 64-bit `Node` cell word for unit tests.
pub(crate) fn test_node(file: u64, local: u64) -> CellWord {
    CellWord::from((file << 32_u32) + local)
}

#[test]
fn store_point_converts_to_stable_point_names() {
    assert_eq!(
        PointName::from(StorePoint::FactoryWorker),
        point_literal(b"store.factory.worker")
    );
    assert_eq!(
        PointName::from(StorePoint::TablesFilled),
        point_literal(b"store.tables.filled")
    );
}

pub(crate) fn table() -> impl TableServicePort {
    ryo_table::factory::new(
        Off,
        ryo_table::row_key::factory::new(Off),
        ryo_table::row_lookup::factory::new(Off, IndexSpare::default()),
    )
}
pub(crate) fn indexes() -> impl KeptIndexesServicePort {
    kept_indexes::factory::new(table().row_lookup(), WorkerShare(1.into()), Off)
}
pub(crate) fn context(
    pool: impl ColumnPoolServicePort,
) -> Rc<impl WorkerTableServicePort<Kit = Off>> {
    let rooms = Rc::new(worker_room::factory::new(WorkerShare(1.into()), Off));
    context_with_instruments(pool, rooms, Off)
}
/// Supply the same recording kit to the worker and its row lifecycle observer.
pub(crate) fn context_with_instruments<I, R>(
    pool: impl ColumnPoolServicePort,
    rooms: Rc<R>,
    kit: I,
) -> Rc<impl WorkerTableServicePort<Kit = I>>
where
    I: Instruments,
    R: WorkerRoomServicePort<Start = I::Start>,
{
    let indexes = Rc::new(indexes());
    let populations =
        packed_population::factory::new(Rc::clone(&rooms), Rc::clone(&indexes), kit.clone());
    Rc::new(worker_table::factory::new(
        pool,
        kit.clone(),
        rooms,
        indexes,
        worker_column::factory::new(kit),
        populations,
    ))
}
pub(crate) fn stores(
    pool: impl ColumnPoolServicePort,
    kit: impl Instruments,
) -> impl TablesServicePort<
    Store = impl WorkerTablesServicePort<
        Packed = PackedTable,
        Prepared = PreparedShape,
        Table = impl Clone
                + Deref<
            Target = WorkerTable<
                impl ColumnPoolServicePort,
                impl WorkerRoomServicePort,
                impl KeptIndexesServicePort,
                impl WorkerColumnServicePort,
                impl PackedPopulationServicePort,
            >,
        >,
    >,
> + Clone
+ Send {
    graph::stores(pool, kit)
}

#[path = "../../tests/support/columns/fake.rs"]
pub(crate) mod pool;

/// A named span with its exact observation sequence.
type RecordedSpan = (PointName, Vec<MeasurementCount>);

/// The most recently closed span, shared only by copies of the injected test instruments.
#[derive(Clone, Default)]
pub(crate) struct SpanProbe(Arc<Mutex<Option<RecordedSpan>>>);

// Identify the shared recording destination even before a single span is emitted.
impl PartialEq for SpanProbe {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for SpanProbe {}

impl Debug for SpanProbe {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_tuple("SpanProbe")
            .field(&Arc::as_ptr(&self.0))
            .finish()
    }
}

impl SpanProbe {
    /// Inspect exact count names, amounts, and originating point.
    pub(crate) fn last(&self) -> Option<RecordedSpan> {
        self.0.lock().expect("span capture").clone()
    }
}
impl Instruments for SpanProbe {
    type Start = PointName;
    fn enter(&self, point: PointName) -> PointName {
        point
    }
    fn leave(&self, start: PointName, counts: &[MeasurementCount]) {
        *self.0.lock().expect("span capture") = Some((start, counts.to_vec()));
    }
    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

/// Expected row transition in a worker or pool span.
pub(crate) fn row_span(point: PointName, input: u64, output: u64) -> RecordedSpan {
    (
        point,
        vec![
            MeasurementCount {
                name: count_literal(b"rows_in"),
                value: input.into(),
            },
            MeasurementCount {
                name: count_literal(b"rows_out"),
                value: output.into(),
            },
        ],
    )
}

/// Exactly one implementation applies to a local type. If a concrete type becomes
/// `Send`, both markers apply and the assertion fails to compile with E0283.
pub(crate) trait WorkerLocal<Marker> {
    /// Ask type inference to select the unique applicable marker.
    fn require_local(&self) {}
}

impl<T> WorkerLocal<()> for T {}
impl<T: Send> WorkerLocal<Thread> for T {}

#[test]
fn concrete_worker_and_local_storage_stay_on_the_worker() {
    // Use the private composition that preserves the concrete worker's auto traits.
    let factory = stores(pool::new(Off), Off);
    let mut worker = factory.worker(WorkerShare(1.into()));
    worker.require_local();
    let prepared = worker.prepare(&test_shape(&[("k", CellKind::Number)]));
    prepared.require_local();
    let writer = worker.write(&prepared, 0.into());
    writer.require_local();
    let table = writer.finish();
    table.require_local();
    worker.read(&table).require_local();
    worker.write_filled(&prepared).require_local();
}

/// Supply the same worker operations for the packing and worker checks.
pub(crate) fn worker_operations<C>(
    context: Rc<C>,
    probe: &SpanProbe,
) -> Operations<
    impl DistinctServicePort<C, Table = C::Table>,
    impl PreparedShapeServicePort,
    impl WorkerReaderServicePort<C, Table = C::Table>,
    impl WorkerWriterServicePort<C>,
    impl AnswerRowsServicePort,
>
where
    C: WorkerTableServicePort<Kit = SpanProbe>,
{
    Operations {
        distinct: concepts::distinct::factory::new(
            Rc::clone(&context),
            table().row_key(),
            probe.clone(),
        ),
        shapes: concepts::prepared_shape::factory::new(Off),
        readers: concepts::worker_reader::factory::new(probe.clone()),
        writers: concepts::worker_writer::factory::new(context, probe.clone()),
        answers: concepts::answer_rows::factory::new(
            |shape, room_count| {
                concepts::answer_writer::factory::new(
                    shape,
                    room_count,
                    |decl, rows| concepts::answer_reader::factory::new(decl, rows, &Off),
                    &Off,
                )
            },
            Off,
        ),
    }
}
/// Bind the column codec and receiver to this worker's room and share.
pub(crate) fn column_storage<R, H>(
    rooms: Rc<R>,
    share: H,
) -> ColumnStorage<impl PackedWordsServicePort, impl PackedTableServicePort, impl TableServicePort, H>
where
    R: WorkerRoomServicePort,
{
    ColumnStorage {
        encoder: concepts::packed_words::factory::new(Off),
        receiver: concepts::packed_table::factory::new(
            rooms,
            |block| concepts::packed_reader::factory::new(block, &Off),
            Off,
        ),
        translator: table(),
        share,
    }
}
