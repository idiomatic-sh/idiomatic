//! Assemble worker-local stores at the test and replay boundary.
use instrumentation::Instruments;
use ryo_store::tables;
use ryo_store::tables::concepts::kept_indexes::interface::KeptIndexesServicePort;
use ryo_store::tables::concepts::packed_population::interface::PackedPopulationServicePort;
use ryo_store::tables::concepts::packed_table::types::PackedTable;
use ryo_store::tables::concepts::prepared_shape::types::PreparedShape;
use ryo_store::tables::concepts::store::interface::{ColumnStorage, Operations};
use ryo_store::tables::concepts::worker_column::interface::WorkerColumnServicePort;
use ryo_store::tables::concepts::worker_room::interface::WorkerRoomServicePort;
use ryo_store::tables::concepts::worker_table::types::WorkerTable;
use ryo_store::tables::concepts::{
    answer_rows, distinct, kept_indexes, packed_population, packed_table, packed_words,
    prepared_shape, store, worker_column, worker_reader, worker_room, worker_table, worker_writer,
};
use ryo_table::column_pool::interface::ColumnPoolServicePort;
use ryo_table::row_key::interface::RowKeyServicePort;
use ryo_table::row_lookup::interface::RowLookupServicePort;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort;
use ryo_table::tables::interface::TablesServicePort;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::ops::Deref;
use std::rc::Rc;

/// Bind a new isolated room and worker context on the calling thread for each share.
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
    let instruments = kit.clone();
    let inspect_kit = kit.clone();
    let inspect = move |block: &PackedTable| {
        tables::concepts::packed_reader::factory::new(block, &inspect_kit)
    };
    let worker_reader = inspect.clone();
    ryo_store::factory::new(
        move |share: WorkerShare| {
            let guard = pool.share(share);
            let rooms = Rc::new(worker_room::factory::new(share, kit.clone()));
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
                lookup.clone(),
                share,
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

/// Select production table services and use the caller’s pool and instruments.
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
    let table = ryo_table::factory::new(
        kit.clone(),
        ryo_table::row_key::factory::new(kit.clone()),
        ryo_table::row_lookup::factory::new(kit.clone(), IndexSpare::default()),
    );
    bind(
        pool,
        table.clone().row_key(),
        table.clone().row_lookup(),
        table,
        kit,
    )
}
