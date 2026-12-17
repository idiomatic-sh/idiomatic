//! Expose caller-configured workers and packed readers through the table contract.
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::tables::{interface::TablesServicePort, types::WorkerShare};
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Use the caller’s worker constructor and independent packed reader for this run.
///
/// # Worker isolation
///
/// The selected store factory and packed results can cross threads. Its workers, tables,
/// readers, writers, fillers and prepared shapes stay on their originating worker.
/// The following examples all use the same production services and a test column pool.
///
/// ```
/// # use ryo_table::tables::{interface::TablesServicePort, types::WorkerShare};
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # use ryo_table::table_write::interface::TableWriteServicePort;
/// # use ryo_table::pack_tables::interface::PackTablesServicePort;
/// # use ryo_table::stored_read::interface::StoredReadServicePort;
/// # use ryo_table::table::types::{CellWord, PackedColumn};
/// # fn require_send<T: Send>(_: T) {}
/// # #[path = "../tests/support/store/builder.rs"] mod graph;
/// # #[path = "../tests/support/columns/fake.rs"] mod pool;
/// # use instrumentation::Off;
/// # use ryo_table::table::schema::Shape;
/// # use ryo_table::table::types::{CellKind, ShapeColumn};
/// # let stores = graph::stores(pool::new(Off), Off);
/// # let declaration = Shape::from(vec![ShapeColumn { name: "value".to_owned().into(), kind: CellKind::Number }]);
/// # let mut worker = stores.worker(WorkerShare(1.into()));
/// # let shape = worker.prepare(&declaration);
/// # let mut writer = worker.write(&shape, 1.into());
/// # writer.row(&[17_u64.into()]);
/// # let table = writer.finish();
/// assert_eq!(worker.read(&table).cell(0.into(), 0.into()), CellWord::from(17_u64));
/// let packed = worker.pack(&table, 1_u64.into(), [PackedColumn::Original]).unwrap();
/// let _filler = worker.write_filled(&shape);
/// require_send(packed);
/// require_send(stores);
/// ```
///
/// ```compile_fail,E0277
/// # use ryo_table::tables::{interface::TablesServicePort, types::WorkerShare};
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # use ryo_table::table_write::interface::TableWriteServicePort;
/// # fn require_send<T: Send>(_: T) {}
/// # #[path = "../tests/support/store/builder.rs"] mod graph;
/// # #[path = "../tests/support/columns/fake.rs"] mod pool;
/// # use instrumentation::Off;
/// # use ryo_table::table::schema::Shape;
/// # use ryo_table::table::types::{CellKind, ShapeColumn};
/// # let stores = graph::stores(pool::new(Off), Off);
/// # let declaration = Shape::from(vec![ShapeColumn { name: "value".to_owned().into(), kind: CellKind::Number }]);
/// # let mut worker = stores.worker(WorkerShare(1.into()));
/// # let shape = worker.prepare(&declaration);
/// # let mut writer = worker.write(&shape, 1.into());
/// # writer.row(&[17_u64.into()]);
/// # let table = writer.finish();
/// require_send(worker);
/// ```
///
/// ```compile_fail,E0277
/// # use ryo_table::tables::{interface::TablesServicePort, types::WorkerShare};
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # use ryo_table::table_write::interface::TableWriteServicePort;
/// # fn require_send<T: Send>(_: T) {}
/// # #[path = "../tests/support/store/builder.rs"] mod graph;
/// # #[path = "../tests/support/columns/fake.rs"] mod pool;
/// # use instrumentation::Off;
/// # use ryo_table::table::schema::Shape;
/// # use ryo_table::table::types::{CellKind, ShapeColumn};
/// # let stores = graph::stores(pool::new(Off), Off);
/// # let declaration = Shape::from(vec![ShapeColumn { name: "value".to_owned().into(), kind: CellKind::Number }]);
/// # let mut worker = stores.worker(WorkerShare(1.into()));
/// # let shape = worker.prepare(&declaration);
/// # let mut writer = worker.write(&shape, 1.into());
/// # writer.row(&[17_u64.into()]);
/// # let table = writer.finish();
/// require_send(table);
/// ```
///
/// ```compile_fail,E0277
/// # use ryo_table::tables::{interface::TablesServicePort, types::WorkerShare};
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # use ryo_table::table_write::interface::TableWriteServicePort;
/// # fn require_send<T: Send>(_: T) {}
/// # #[path = "../tests/support/store/builder.rs"] mod graph;
/// # #[path = "../tests/support/columns/fake.rs"] mod pool;
/// # use instrumentation::Off;
/// # use ryo_table::table::schema::Shape;
/// # use ryo_table::table::types::{CellKind, ShapeColumn};
/// # let stores = graph::stores(pool::new(Off), Off);
/// # let declaration = Shape::from(vec![ShapeColumn { name: "value".to_owned().into(), kind: CellKind::Number }]);
/// # let mut worker = stores.worker(WorkerShare(1.into()));
/// # let shape = worker.prepare(&declaration);
/// # let mut writer = worker.write(&shape, 1.into());
/// # writer.row(&[17_u64.into()]);
/// # let table = writer.finish();
/// require_send(worker.read(&table));
/// ```
///
/// ```compile_fail,E0277
/// # use ryo_table::tables::{interface::TablesServicePort, types::WorkerShare};
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # use ryo_table::table_write::interface::TableWriteServicePort;
/// # fn require_send<T: Send>(_: T) {}
/// # #[path = "../tests/support/store/builder.rs"] mod graph;
/// # #[path = "../tests/support/columns/fake.rs"] mod pool;
/// # use instrumentation::Off;
/// # use ryo_table::table::schema::Shape;
/// # use ryo_table::table::types::{CellKind, ShapeColumn};
/// # let stores = graph::stores(pool::new(Off), Off);
/// # let declaration = Shape::from(vec![ShapeColumn { name: "value".to_owned().into(), kind: CellKind::Number }]);
/// # let mut worker = stores.worker(WorkerShare(1.into()));
/// # let shape = worker.prepare(&declaration);
/// # let mut writer = worker.write(&shape, 1.into());
/// # writer.row(&[17_u64.into()]);
/// # let table = writer.finish();
/// require_send(worker.write(&shape, 1.into()));
/// ```
///
/// ```compile_fail,E0277
/// # use ryo_table::tables::{interface::TablesServicePort, types::WorkerShare};
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # use ryo_table::table_write::interface::TableWriteServicePort;
/// # fn require_send<T: Send>(_: T) {}
/// # #[path = "../tests/support/store/builder.rs"] mod graph;
/// # #[path = "../tests/support/columns/fake.rs"] mod pool;
/// # use instrumentation::Off;
/// # use ryo_table::table::schema::Shape;
/// # use ryo_table::table::types::{CellKind, ShapeColumn};
/// # let stores = graph::stores(pool::new(Off), Off);
/// # let declaration = Shape::from(vec![ShapeColumn { name: "value".to_owned().into(), kind: CellKind::Number }]);
/// # let mut worker = stores.worker(WorkerShare(1.into()));
/// # let shape = worker.prepare(&declaration);
/// # let mut writer = worker.write(&shape, 1.into());
/// # writer.row(&[17_u64.into()]);
/// # let table = writer.finish();
/// require_send(worker.write_filled(&shape));
/// ```
///
/// ```compile_fail,E0277
/// # use ryo_table::tables::{interface::TablesServicePort, types::WorkerShare};
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # use ryo_table::table_write::interface::TableWriteServicePort;
/// # fn require_send<T: Send>(_: T) {}
/// # #[path = "../tests/support/store/builder.rs"] mod graph;
/// # #[path = "../tests/support/columns/fake.rs"] mod pool;
/// # use instrumentation::Off;
/// # use ryo_table::table::schema::Shape;
/// # use ryo_table::table::types::{CellKind, ShapeColumn};
/// # let stores = graph::stores(pool::new(Off), Off);
/// # let declaration = Shape::from(vec![ShapeColumn { name: "value".to_owned().into(), kind: CellKind::Number }]);
/// # let mut worker = stores.worker(WorkerShare(1.into()));
/// # let shape = worker.prepare(&declaration);
/// # let mut writer = worker.write(&shape, 1.into());
/// # writer.row(&[17_u64.into()]);
/// # let table = writer.finish();
/// require_send(shape);
/// ```
///
/// ```compile_fail,E0616
/// # use ryo_table::tables::{interface::TablesServicePort, types::WorkerShare};
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # use ryo_table::table_write::interface::TableWriteServicePort;
/// # fn require_send<T: Send>(_: T) {}
/// # #[path = "../tests/support/store/builder.rs"] mod graph;
/// # #[path = "../tests/support/columns/fake.rs"] mod pool;
/// # use instrumentation::Off;
/// # use ryo_table::table::schema::Shape;
/// # use ryo_table::table::types::{CellKind, ShapeColumn};
/// # let stores = graph::stores(pool::new(Off), Off);
/// # let declaration = Shape::from(vec![ShapeColumn { name: "value".to_owned().into(), kind: CellKind::Number }]);
/// # let mut worker = stores.worker(WorkerShare(1.into()));
/// # let shape = worker.prepare(&declaration);
/// # let mut writer = worker.write(&shape, 1.into());
/// # writer.row(&[17_u64.into()]);
/// # let table = writer.finish();
/// let _ = &table.inner;
/// ```
pub fn new<F, S, R, V>(
    open: F,
    inspect: R,
    kit: impl Instruments,
) -> impl TablesServicePort<Store = S> + Clone + Send
where
    F: Fn(WorkerShare) -> S + Clone + Sync + Send,
    S: WorkerTablesServicePort,
    R: Fn(&S::Packed) -> V + Clone + Send + Sync,
    V: StoredReadServicePort + 'static,
{
    crate::tables::factory::new(open, inspect, kit)
}
