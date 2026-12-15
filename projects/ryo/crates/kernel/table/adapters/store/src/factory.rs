//! Compose a worker-local graph for each worker share.
use crate::tables;
use crate::tables::concepts::{
    answer_rows, distinct, kept_indexes, packed_table, packed_words, population, prepared_shape,
    store, worker_column, worker_reader, worker_room, worker_table, worker_writer,
};
use instrumentation::Instruments;
use ryo_table::column_pool::interface::ColumnPoolServicePort;
use ryo_table::row_key::interface::RowKeyServicePort;
use ryo_table::row_lookup::interface::RowLookupServicePort;
use ryo_table::table::interface::TableServicePort;
use ryo_table::tables::interface::TablesServicePort;
use std::cell::RefCell;
use std::rc::Rc;
/// Bind the run’s pool, row grouping, index builder, word translator and recording kit.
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
    Store: ryo_table::worker_tables::interface::WorkerTablesServicePort<
        Packed = packed_table::types::PackedTable,
        Prepared = prepared_shape::types::PreparedShape,
        Table = worker_table::types::WorkerTable<
            impl worker_table::interface::WorkerTableServicePort,
        >,
    >,
> + Clone
+ Send {
    let instruments = kit.clone();
    tables::factory::new(
        move |share: ryo_table::tables::types::WorkerShare| {
            let guard = pool.share(share);
            let worker_pool = pool.for_share(&guard);
            let room = Rc::new(worker_room::types::WorkerRoom::default());
            let rooms = Rc::new(worker_room::factory::new(Rc::clone(&room), kit.clone()));
            let indexes = Rc::new(kept_indexes::factory::new(
                RefCell::new(lookup.clone()),
                kit.clone(),
            ));
            let columns = worker_column::factory::new(kit.clone());
            let populations =
                population::factory::new(Rc::clone(&rooms), Rc::clone(&indexes), kit.clone());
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
            let encoder = packed_words::factory::new(kit.clone());
            let receiver = packed_table::factory::new(room, kit.clone());
            let answers = answer_rows::factory::new(kit.clone());
            let shapes = prepared_shape::factory::new(kit.clone());
            let readers = worker_reader::factory::new(kit.clone());
            store::factory::new(
                context,
                kit.clone(),
                (distinct, shapes, readers, writers, answers),
                (encoder, receiver, table.clone()),
                guard,
            )
        },
        instruments,
    )
}
