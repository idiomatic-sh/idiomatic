//! Expose caller-configured workers and packed readers through the table contract.
use instrumentation::Instruments;
use ryo_table::stored_read::interface::StoredReadServicePort;
use ryo_table::tables::{interface::TablesServicePort, types::WorkerShare};
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// Use the caller’s worker constructor and independent packed reader for this run.
///
/// # Worker isolation
///
/// A factory can cross threads. The public contract makes no such promise for
/// its worker, local table, borrowed reader, writer, filler or prepared shape.
/// The examples check what a caller can do through the public contract. The
/// store's unit tests also check the concrete types before their erasure.
///
/// ```compile_fail,E0277
/// # use ryo_table::tables::interface::TablesServicePort;
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # use ryo_table::table_write::interface::TableWriteServicePort;
/// # use ryo_table::table::schema::Shape;
/// # use ryo_table::tables::types::WorkerShare;
/// # fn require_send<T: Send>(_: T) {}
/// # use ryo_table::stored_read::interface::StoredReadServicePort;
/// # fn check<S, V>(open: impl Fn(WorkerShare) -> S + Clone + Send + Sync,
/// #     inspect: impl Fn(&S::Packed) -> V + Clone + Send + Sync, declaration: &Shape)
/// # where S: WorkerTablesServicePort, V: StoredReadServicePort + 'static {
/// #     let stores = ryo_store::factory::new(open, inspect, instrumentation::Off);
/// #     let mut worker = stores.worker(WorkerShare(1.into()));
/// #     let shape = worker.prepare(declaration);
///     require_send(worker);
/// # }
/// ```
///
/// ```compile_fail,E0277
/// # use ryo_table::tables::interface::TablesServicePort;
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # use ryo_table::table_write::interface::TableWriteServicePort;
/// # use ryo_table::table::schema::Shape;
/// # use ryo_table::tables::types::WorkerShare;
/// # fn require_send<T: Send>(_: T) {}
/// # use ryo_table::stored_read::interface::StoredReadServicePort;
/// # fn check<S, V>(open: impl Fn(WorkerShare) -> S + Clone + Send + Sync,
/// #     inspect: impl Fn(&S::Packed) -> V + Clone + Send + Sync, declaration: &Shape)
/// # where S: WorkerTablesServicePort, V: StoredReadServicePort + 'static {
/// #     let stores = ryo_store::factory::new(open, inspect, instrumentation::Off);
/// #     let mut worker = stores.worker(WorkerShare(1.into()));
/// #     let shape = worker.prepare(declaration);
///     require_send(worker.write(&shape, 1.into()).finish());
/// # }
/// ```
///
/// ```compile_fail,E0277
/// # use ryo_table::tables::interface::TablesServicePort;
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # use ryo_table::table_write::interface::TableWriteServicePort;
/// # use ryo_table::table::schema::Shape;
/// # use ryo_table::tables::types::WorkerShare;
/// # fn require_send<T: Send>(_: T) {}
/// # use ryo_table::stored_read::interface::StoredReadServicePort;
/// # fn check<S, V>(open: impl Fn(WorkerShare) -> S + Clone + Send + Sync,
/// #     inspect: impl Fn(&S::Packed) -> V + Clone + Send + Sync, declaration: &Shape)
/// # where S: WorkerTablesServicePort, V: StoredReadServicePort + 'static {
/// #     let stores = ryo_store::factory::new(open, inspect, instrumentation::Off);
/// #     let mut worker = stores.worker(WorkerShare(1.into()));
/// #     let shape = worker.prepare(declaration);
/// #     let table = worker.write(&shape, 1.into()).finish();
///     require_send(worker.read(&table));
/// # }
/// ```
///
/// ```compile_fail,E0277
/// # use ryo_table::tables::interface::TablesServicePort;
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # use ryo_table::table_write::interface::TableWriteServicePort;
/// # use ryo_table::table::schema::Shape;
/// # use ryo_table::tables::types::WorkerShare;
/// # fn require_send<T: Send>(_: T) {}
/// # use ryo_table::stored_read::interface::StoredReadServicePort;
/// # fn check<S, V>(open: impl Fn(WorkerShare) -> S + Clone + Send + Sync,
/// #     inspect: impl Fn(&S::Packed) -> V + Clone + Send + Sync, declaration: &Shape)
/// # where S: WorkerTablesServicePort, V: StoredReadServicePort + 'static {
/// #     let stores = ryo_store::factory::new(open, inspect, instrumentation::Off);
/// #     let mut worker = stores.worker(WorkerShare(1.into()));
/// #     let shape = worker.prepare(declaration);
///     require_send(worker.write(&shape, 1.into()));
/// # }
/// ```
///
/// ```compile_fail,E0277
/// # use ryo_table::tables::interface::TablesServicePort;
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # use ryo_table::table_write::interface::TableWriteServicePort;
/// # use ryo_table::table::schema::Shape;
/// # use ryo_table::tables::types::WorkerShare;
/// # fn require_send<T: Send>(_: T) {}
/// # use ryo_table::stored_read::interface::StoredReadServicePort;
/// # fn check<S, V>(open: impl Fn(WorkerShare) -> S + Clone + Send + Sync,
/// #     inspect: impl Fn(&S::Packed) -> V + Clone + Send + Sync, declaration: &Shape)
/// # where S: WorkerTablesServicePort, V: StoredReadServicePort + 'static {
/// #     let stores = ryo_store::factory::new(open, inspect, instrumentation::Off);
/// #     let mut worker = stores.worker(WorkerShare(1.into()));
/// #     let shape = worker.prepare(declaration);
///     require_send(worker.write_filled(&shape));
/// # }
/// ```
///
/// ```compile_fail,E0277
/// # use ryo_table::tables::interface::TablesServicePort;
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # use ryo_table::table_write::interface::TableWriteServicePort;
/// # use ryo_table::table::schema::Shape;
/// # use ryo_table::tables::types::WorkerShare;
/// # fn require_send<T: Send>(_: T) {}
/// # use ryo_table::stored_read::interface::StoredReadServicePort;
/// # fn check<S, V>(open: impl Fn(WorkerShare) -> S + Clone + Send + Sync,
/// #     inspect: impl Fn(&S::Packed) -> V + Clone + Send + Sync, declaration: &Shape)
/// # where S: WorkerTablesServicePort, V: StoredReadServicePort + 'static {
/// #     let stores = ryo_store::factory::new(open, inspect, instrumentation::Off);
/// #     let mut worker = stores.worker(WorkerShare(1.into()));
/// #     let shape = worker.prepare(declaration);
///     require_send(shape);
/// # }
/// ```
///
/// ```compile_fail,E0609
/// # use ryo_table::tables::interface::TablesServicePort;
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # use ryo_table::table_write::interface::TableWriteServicePort;
/// # use ryo_table::table::schema::Shape;
/// # use ryo_table::tables::types::WorkerShare;
/// # fn require_send<T: Send>(_: T) {}
/// # use ryo_table::stored_read::interface::StoredReadServicePort;
/// # fn check<S, V>(open: impl Fn(WorkerShare) -> S + Clone + Send + Sync,
/// #     inspect: impl Fn(&S::Packed) -> V + Clone + Send + Sync, declaration: &Shape)
/// # where S: WorkerTablesServicePort, V: StoredReadServicePort + 'static {
/// #     let stores = ryo_store::factory::new(open, inspect, instrumentation::Off);
/// #     let mut worker = stores.worker(WorkerShare(1.into()));
/// #     let shape = worker.prepare(declaration);
/// #     let table = worker.write(&shape, 1.into()).finish();
///     let _ = table.inner;
/// # }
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
