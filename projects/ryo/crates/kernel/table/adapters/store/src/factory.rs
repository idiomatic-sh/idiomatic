//! Compose a worker-local graph for each worker share.
use crate::tables;
use crate::tables::concepts::packed_table::types::PackedTable;
use crate::tables::concepts::prepared_shape::types::PreparedShape;
use crate::tables::concepts::store::interface::{ColumnStorage, Operations};
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::concepts::worker_table::interface::{WorkerTable, WorkerTableServicePort};
use crate::tables::concepts::{
    answer_rows, distinct, kept_indexes, packed_population, packed_table, packed_words,
    prepared_shape, store, worker_column, worker_reader, worker_room, worker_table, worker_writer,
};
use instrumentation::Instruments;
use ryo_table::column_pool::interface::ColumnPoolServicePort;
use ryo_table::row_key::interface::RowKeyServicePort;
use ryo_table::row_lookup::interface::RowLookupServicePort;
use ryo_table::table::interface::TableServicePort;
use ryo_table::tables::interface::TablesServicePort;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::cell::RefCell;
use std::rc::Rc;

/// Bind the run’s pool, row grouping, index builder, word translator and recording kit.
///
/// # Worker isolation
///
/// A factory can cross threads. The public contract makes no such promise for
/// its worker, local table, borrowed reader, writer, filler or prepared shape.
/// The examples check what a caller can do through the public contract. The
/// store's unit tests also check the concrete types before their erasure.
///
/// ```compile_fail,E0277
/// # use instrumentation::Off;
/// # use ryo_table::column_pool::interface::ColumnPoolServicePort;
/// # use ryo_table::table::interface::TableServicePort;
/// # use ryo_table::tables::interface::TablesServicePort;
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # use ryo_table::table_write::interface::TableWriteServicePort;
/// # use ryo_table::table::schema::Shape;
/// # use ryo_table::tables::types::WorkerShare;
/// # fn require_send<T: Send>(_: T) {}
/// # fn check(pool: impl ColumnPoolServicePort, declaration: &Shape) {
/// #     let services = ryo_table::factory::new(Off, Default::default());
/// #     let stores = ryo_store::factory::new(pool, services.clone().row_key(),
/// #         services.clone().row_lookup(), services, Off);
/// #     let mut worker = stores.worker(WorkerShare(1.into()));
/// #     let shape = worker.prepare(declaration);
///     require_send(worker);
/// # }
/// ```
///
/// ```compile_fail,E0277
/// # use instrumentation::Off;
/// # use ryo_table::column_pool::interface::ColumnPoolServicePort;
/// # use ryo_table::table::interface::TableServicePort;
/// # use ryo_table::tables::interface::TablesServicePort;
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # use ryo_table::table_write::interface::TableWriteServicePort;
/// # use ryo_table::table::schema::Shape;
/// # use ryo_table::tables::types::WorkerShare;
/// # fn require_send<T: Send>(_: T) {}
/// # fn check(pool: impl ColumnPoolServicePort, declaration: &Shape) {
/// #     let services = ryo_table::factory::new(Off, Default::default());
/// #     let stores = ryo_store::factory::new(pool, services.clone().row_key(),
/// #         services.clone().row_lookup(), services, Off);
/// #     let mut worker = stores.worker(WorkerShare(1.into()));
/// #     let shape = worker.prepare(declaration);
///     require_send(worker.write(&shape, 1.into()).finish());
/// # }
/// ```
///
/// ```compile_fail,E0277
/// # use instrumentation::Off;
/// # use ryo_table::column_pool::interface::ColumnPoolServicePort;
/// # use ryo_table::table::interface::TableServicePort;
/// # use ryo_table::tables::interface::TablesServicePort;
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # use ryo_table::table_write::interface::TableWriteServicePort;
/// # use ryo_table::table::schema::Shape;
/// # use ryo_table::tables::types::WorkerShare;
/// # fn require_send<T: Send>(_: T) {}
/// # fn check(pool: impl ColumnPoolServicePort, declaration: &Shape) {
/// #     let services = ryo_table::factory::new(Off, Default::default());
/// #     let stores = ryo_store::factory::new(pool, services.clone().row_key(),
/// #         services.clone().row_lookup(), services, Off);
/// #     let mut worker = stores.worker(WorkerShare(1.into()));
/// #     let shape = worker.prepare(declaration);
/// #     let table = worker.write(&shape, 1.into()).finish();
///     require_send(worker.read(&table));
/// # }
/// ```
///
/// ```compile_fail,E0277
/// # use instrumentation::Off;
/// # use ryo_table::column_pool::interface::ColumnPoolServicePort;
/// # use ryo_table::table::interface::TableServicePort;
/// # use ryo_table::tables::interface::TablesServicePort;
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # use ryo_table::table_write::interface::TableWriteServicePort;
/// # use ryo_table::table::schema::Shape;
/// # use ryo_table::tables::types::WorkerShare;
/// # fn require_send<T: Send>(_: T) {}
/// # fn check(pool: impl ColumnPoolServicePort, declaration: &Shape) {
/// #     let services = ryo_table::factory::new(Off, Default::default());
/// #     let stores = ryo_store::factory::new(pool, services.clone().row_key(),
/// #         services.clone().row_lookup(), services, Off);
/// #     let mut worker = stores.worker(WorkerShare(1.into()));
/// #     let shape = worker.prepare(declaration);
///     require_send(worker.write(&shape, 1.into()));
/// # }
/// ```
///
/// ```compile_fail,E0277
/// # use instrumentation::Off;
/// # use ryo_table::column_pool::interface::ColumnPoolServicePort;
/// # use ryo_table::table::interface::TableServicePort;
/// # use ryo_table::tables::interface::TablesServicePort;
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # use ryo_table::table_write::interface::TableWriteServicePort;
/// # use ryo_table::table::schema::Shape;
/// # use ryo_table::tables::types::WorkerShare;
/// # fn require_send<T: Send>(_: T) {}
/// # fn check(pool: impl ColumnPoolServicePort, declaration: &Shape) {
/// #     let services = ryo_table::factory::new(Off, Default::default());
/// #     let stores = ryo_store::factory::new(pool, services.clone().row_key(),
/// #         services.clone().row_lookup(), services, Off);
/// #     let mut worker = stores.worker(WorkerShare(1.into()));
/// #     let shape = worker.prepare(declaration);
///     require_send(worker.write_filled(&shape));
/// # }
/// ```
///
/// ```compile_fail,E0277
/// # use instrumentation::Off;
/// # use ryo_table::column_pool::interface::ColumnPoolServicePort;
/// # use ryo_table::table::interface::TableServicePort;
/// # use ryo_table::tables::interface::TablesServicePort;
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # use ryo_table::table_write::interface::TableWriteServicePort;
/// # use ryo_table::table::schema::Shape;
/// # use ryo_table::tables::types::WorkerShare;
/// # fn require_send<T: Send>(_: T) {}
/// # fn check(pool: impl ColumnPoolServicePort, declaration: &Shape) {
/// #     let services = ryo_table::factory::new(Off, Default::default());
/// #     let stores = ryo_store::factory::new(pool, services.clone().row_key(),
/// #         services.clone().row_lookup(), services, Off);
/// #     let mut worker = stores.worker(WorkerShare(1.into()));
/// #     let shape = worker.prepare(declaration);
///     require_send(shape);
/// # }
/// ```
///
/// ```compile_fail,E0609
/// # use instrumentation::Off;
/// # use ryo_table::column_pool::interface::ColumnPoolServicePort;
/// # use ryo_table::table::interface::TableServicePort;
/// # use ryo_table::tables::interface::TablesServicePort;
/// # use ryo_table::worker_tables::interface::WorkerTablesServicePort;
/// # use ryo_table::table_write::interface::TableWriteServicePort;
/// # use ryo_table::table::schema::Shape;
/// # use ryo_table::tables::types::WorkerShare;
/// # fn require_send<T: Send>(_: T) {}
/// # fn check(pool: impl ColumnPoolServicePort, declaration: &Shape) {
/// #     let services = ryo_table::factory::new(Off, Default::default());
/// #     let stores = ryo_store::factory::new(pool, services.clone().row_key(),
/// #         services.clone().row_lookup(), services, Off);
/// #     let mut worker = stores.worker(WorkerShare(1.into()));
/// #     let shape = worker.prepare(declaration);
/// #     let table = worker.write(&shape, 1.into()).finish();
///     let _ = table.inner;
/// # }
/// ```
pub fn new(
    pool: impl ColumnPoolServicePort,
    keys: impl RowKeyServicePort,
    lookup: impl RowLookupServicePort,
    table: impl TableServicePort,
    kit: impl Instruments,
) -> impl TablesServicePort + Clone + Send {
    bind(pool, keys, lookup, table, kit)
}

/// Compose the concrete graph, retaining handle projections for internal structural checks.
/// Bind the run’s pool, row grouping, index builder, word translator and recording kit.
pub(crate) fn bind(
    pool: impl ColumnPoolServicePort,
    keys: impl RowKeyServicePort,
    lookup: impl RowLookupServicePort,
    table: impl TableServicePort,
    kit: impl Instruments,
) -> impl TablesServicePort<
    Store = impl WorkerTablesServicePort<
        Packed = PackedTable,
        Prepared = PreparedShape,
        Table = WorkerTable<impl WorkerTableServicePort>,
    >,
> + Clone
+ Send {
    let instruments = kit.clone();
    let inspect_kit = kit.clone();
    let inspect = move |block: &PackedTable| {
        tables::concepts::packed_reader::factory::new(block, &inspect_kit)
    };
    let worker_reader = inspect.clone();
    tables::factory::new(
        move |share: WorkerShare| {
            let guard = pool.share(share);
            let room = Rc::new(WorkerRoom::default());
            let rooms = Rc::new(worker_room::factory::new(Rc::clone(&room), kit.clone()));
            let storage = ColumnStorage {
                encoder: packed_words::factory::new(kit.clone()),
                receiver: packed_table::factory::new(
                    Rc::clone(&rooms),
                    worker_reader.clone(),
                    kit.clone(),
                ),
                translator: table.clone(),
                share: guard,
            };
            let worker_pool = pool.for_share(&storage.share);
            let indexes = Rc::new(kept_indexes::factory::new(
                RefCell::new(lookup.clone()),
                kit.clone(),
            ));
            let columns = worker_column::factory::new(kit.clone());
            let populations = packed_population::factory::new(
                Rc::clone(&rooms),
                Rc::clone(&indexes),
                kit.clone(),
            );
            let context = Rc::new(worker_table::factory::new(
                worker_pool,
                kit.clone(),
                rooms,
                indexes,
                columns,
                populations,
            ));
            let writers = worker_writer::factory::new(Rc::clone(&context), kit.clone());
            let distinct = distinct::factory::new(Rc::clone(&context), keys.clone(), kit.clone());
            let answer_kit = kit.clone();
            let answers = answer_rows::factory::new(
                move |shape, capacity| {
                    let read_kit = answer_kit.clone();
                    tables::concepts::answer_writer::factory::new(
                        shape,
                        capacity,
                        move |decl, rows| {
                            tables::concepts::answer_reader::factory::new(decl, rows, &read_kit)
                        },
                        &answer_kit,
                    )
                },
                kit.clone(),
            );
            let shapes = prepared_shape::factory::new(kit.clone());
            let readers = worker_reader::factory::new(kit.clone());
            store::factory::new(
                context,
                kit.clone(),
                Operations {
                    distinct,
                    shapes,
                    readers,
                    writers,
                    answers,
                },
                storage,
            )
        },
        inspect,
        instruments,
    )
}
