//! Unit tests for `distinct` row deduplication and `DistinctKeys` iteration.

use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::types_test::{test_node, test_shape};
use instrumentation::Off;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::CellKind;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::Count;
use ryo_table::table::types::RowCount;
use ryo_table::table::types::RowNumber;
use ryo_table::table_fill::interface::TableFillServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::rc::Rc;

#[test]
fn distinct_table_and_keys_deduplicate_in_order() {
    let pool = crate::tables::types_test::pool::new(Off);
    let room = Rc::new(WorkerRoom::default());
    let context = crate::tables::types_test::context(pool, room);
    let tables = Rc::clone(&context);
    let distinct = super::factory::new(context, crate::tables::types_test::table().row_key(), Off);
    check(&distinct, &tables);
}
fn check<C>(
    distinct: &impl super::interface::DistinctServicePort<
        C,
        Table = crate::tables::concepts::worker_table::interface::WorkerTable<C>,
    >,
    tables: &Rc<C>,
) where
    C: crate::tables::concepts::worker_table::interface::WorkerTableServicePort,
{
    let shape = test_shape(&[("k", CellKind::Number)]);
    let table = tables.wrap_owned(
        shape,
        RowCount::from(4),
        vec![vec![
            CellWord::from(9_u64),
            CellWord::from(2_u64),
            CellWord::from(9_u64),
            CellWord::from(5_u64),
        ]],
    );
    let storage = &table.inner.as_deref().expect("table inner").storage;
    assert_eq!(
        distinct
            .distinct_keys_for(storage, ColumnNumber::from(0))
            .collect::<Vec<_>>(),
        vec![
            CellWord::from(2_u64),
            CellWord::from(5_u64),
            CellWord::from(9_u64),
        ]
    );
    let deduped = distinct.distinct(table);
    assert_eq!(RowCount::from(&deduped), RowCount::from(3));
}

#[test]
fn distinct_filled_table_compares_in_place_without_copying_when_already_distinct() {
    let stores = crate::tables::types_test::stores(crate::tables::types_test::pool::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[("node", CellKind::Node), ("num", CellKind::Number)]);
    let prepared = store.prepare(&shape);

    // Already distinct filled table returns the exact same backing Rc.
    let mut fill1 = store.write_filled(&prepared);
    fill1.column(vec![test_node(1, 10), test_node(1, 20)]);
    fill1.column(vec![CellWord::from(100_u64), CellWord::from(200_u64)]);
    let slot1 = match fill1.filled() {
        Ok(slot) => slot,
        Err(error) => panic!("fill1 failed: {error:?}"),
    };
    let bound1 = store.bound(&slot1);
    let before_rc = Rc::clone(bound1.inner_rc().expect("bound table inner"));
    let kept1 = store.distinct(bound1);
    assert!(Rc::ptr_eq(
        &before_rc,
        kept1.inner_rc().expect("kept table inner")
    ));

    // Filled table with duplicates after Node low-mask translation deduplicates in order.
    let mut fill2 = store.write_filled(&prepared);
    fill2.column(vec![test_node(1, 10), test_node(2, 10), test_node(1, 30)]);
    fill2.column(vec![
        CellWord::from(5_u64),
        CellWord::from(5_u64),
        CellWord::from(6_u64),
    ]);
    let slot2 = match fill2.filled() {
        Ok(slot) => slot,
        Err(error) => panic!("fill2 failed: {error:?}"),
    };
    let bound2 = store.bound(&slot2);
    let dedup2 = store.distinct(bound2);
    let reader = store.read(&dedup2);
    assert_eq!(reader.rows(), RowCount::from(2));
    assert_eq!(
        reader.cell(RowNumber::from(0), ColumnNumber::from(0)),
        CellWord::from(10_u64)
    );
    assert_eq!(
        reader.cell(RowNumber::from(1), ColumnNumber::from(0)),
        CellWord::from(30_u64)
    );
}

use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::table::interface::TableServicePort as _;
