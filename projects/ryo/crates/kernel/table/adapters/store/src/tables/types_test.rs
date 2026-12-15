//! Unit tests for `StorePoint` conversions and shared test shape helper.

use super::types::StorePoint;
use instrumentation::{PointName, point_literal};
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::ShapeColumn;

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

use super::concepts::{kept_indexes, population, worker_column, worker_room, worker_table};
use instrumentation::Off;
use std::rc::Rc;
pub(crate) fn table() -> impl ryo_table::table::interface::TableServicePort {
    ryo_table::factory::new(Off, ryo_table::row_lookup::types::IndexSpare::default())
}
pub(crate) fn indexes() -> impl kept_indexes::interface::KeptIndexesServicePort {
    kept_indexes::factory::new(std::cell::RefCell::new(table().row_lookup()), Off)
}
pub(crate) fn context(
    pool: impl ryo_table::column_pool::interface::ColumnPoolServicePort,
    room: Rc<worker_room::types::WorkerRoom>,
) -> Rc<impl worker_table::interface::WorkerTableServicePort<Kit = Off>> {
    context_with_instruments(pool, room, Off)
}
/// Supply the same recording kit to the worker and its row lifecycle observer.
pub(crate) fn context_with_instruments<I>(
    pool: impl ryo_table::column_pool::interface::ColumnPoolServicePort,
    room: Rc<worker_room::types::WorkerRoom>,
    kit: I,
) -> Rc<impl worker_table::interface::WorkerTableServicePort<Kit = I>>
where
    I: Instruments,
{
    let rooms = Rc::new(worker_room::factory::new(room, kit.clone()));
    let indexes = Rc::new(indexes());
    let populations = population::factory::new(Rc::clone(&rooms), Rc::clone(&indexes), kit.clone());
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
    pool: impl ryo_table::column_pool::interface::ColumnPoolServicePort,
    kit: impl Instruments,
) -> impl ryo_table::tables::interface::TablesServicePort<
    Store = impl ryo_table::worker_tables::interface::WorkerTablesServicePort<
        Packed = crate::tables::concepts::packed_table::types::PackedTable,
        Prepared = crate::tables::concepts::prepared_shape::types::PreparedShape,
        Table = worker_table::interface::WorkerTable<
            impl worker_table::interface::WorkerTableServicePort,
        >,
    >,
> + Clone
+ Send {
    let table = ryo_table::factory::new(
        kit.clone(),
        ryo_table::row_lookup::types::IndexSpare::default(),
    );
    crate::factory::bind(
        pool,
        table.clone().row_key(),
        table.clone().row_lookup(),
        table,
        kit,
    )
}

use ryo_table::table::interface::TableServicePort as _;

#[path = "../../tests/support/columns/fake.rs"]
pub(crate) mod pool;

use instrumentation::{Instruments, MeasurementCount, OutcomeName};
use std::sync::{Arc, Mutex};

/// A named span with its exact observation sequence.
type RecordedSpan = (PointName, Vec<MeasurementCount>);

/// The most recently closed span, shared only by copies of the injected test instruments.
#[derive(Clone, Default)]
pub(crate) struct SpanProbe(Arc<Mutex<Option<RecordedSpan>>>);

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
    use instrumentation::count_literal;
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
impl<T: Send> WorkerLocal<std::thread::Thread> for T {}

#[test]
fn concrete_worker_and_local_storage_stay_on_the_worker() {
    use ryo_table::table_write::interface::TableWriteServicePort as _;
    use ryo_table::tables::{interface::TablesServicePort as _, types::WorkerShare};
    use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
    // Use the private composition that preserves the concrete worker's auto traits.
    let factory = stores(pool::new(Off), Off);
    let mut worker = factory.worker(WorkerShare(1.into()));
    worker.require_local();
    let prepared = worker.prepare(&test_shape(&[("k", CellKind::Number)]));
    prepared.require_local();
    let table = worker.write(&prepared, 0.into()).finish();
    table.require_local();
}
