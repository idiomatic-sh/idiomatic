//! Unit tests for `distinct` row deduplication and `DistinctKeys` iteration.

use super::interface::Distinct as _;

use crate::column_pool::service::ColumnPoolService;
use crate::tables::concepts::worker_reader::interface::TableView as _;
use crate::tables::concepts::worker_table::interface::TableHandles as _;

use crate::tables::types_test::{test_node, test_shape};
use instrumentation::Off;
use ryo_table::{
    CellKind, CellWord, ColumnNumber, Count, RowCount, RowNumber, StoreFactory as _,
    StoredRead as _, TableFill as _, Tables as _, WorkerShare,
};
use std::rc::Rc;

#[test]
fn distinct_table_and_keys_deduplicate_in_order() {
    let shape = test_shape(&[("k", CellKind::Number)]);
    let pool = ColumnPoolService::new(Off);
    let worker = crate::tables::types_test::worker_builder::stores(pool, Off)
        .worker(WorkerShare(Count::from(1)));
    let tables = &worker.parts.context;
    let distinct = &worker.parts.distinct;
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
    let storage = &table.inner().expect("table inner").storage;
    let keys: Vec<CellWord> = distinct
        .distinct_keys_for(storage, ColumnNumber::from(0))
        .collect();
    assert_eq!(
        keys,
        vec![
            CellWord::from(2_u64),
            CellWord::from(5_u64),
            CellWord::from(9_u64),
        ]
    );
    let deduped = distinct.distinct(table);
    assert_eq!(deduped.row_count(), RowCount::from(3));
}

#[test]
fn distinct_filled_table_compares_in_place_without_copying_when_already_distinct() {
    let stores =
        crate::tables::types_test::worker_builder::stores(ColumnPoolService::new(Off), Off);
    let mut store = stores.worker(WorkerShare(Count::from(1)));
    let shape = test_shape(&[("node", CellKind::Node), ("num", CellKind::Number)]);
    let prepared = store.prepare(&shape);

    // Already distinct filled table returns the exact same backing Rc.
    let mut fill1 = store.write_filled(&prepared);
    fill1.column(vec![test_node(1, 10), test_node(1, 20)]);
    fill1.column(vec![CellWord::from(100_u64), CellWord::from(200_u64)]);
    let slot1 = match store.filled(fill1) {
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
    let slot2 = match store.filled(fill2) {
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

#[test]
fn distinct_keys_recycle_the_same_buffer_only_after_the_last_cursor_drops() {
    use super::types::DistinctKeysStorage;
    use crate::tables::concepts::worker_room::interface::{KeyScratch as _, WorkerRooms as _};
    let worker =
        crate::tables::types_test::worker_builder::stores(ColumnPoolService::new(Off), Off)
            .worker(WorkerShare(Count::from(1)));
    let context = &worker.parts.context;
    let room = context.rooms().share_room();
    let table = context.wrap_owned(
        test_shape(&[("k", CellKind::Number)]),
        RowCount::from(3),
        vec![vec![3_u64.into(), 1_u64.into(), 3_u64.into()]],
    );
    let column = ColumnNumber::from(0);
    let keys = worker.each_key(&table, column);
    let original = match &keys.storage {
        DistinctKeysStorage::Shared(shared) => shared.words.borrow().as_ptr(),
        DistinctKeysStorage::Inline { .. } | DistinctKeysStorage::Sequence { .. } => {
            panic!("owned columns require a sorted key buffer")
        }
    };
    let cursor = keys.clone();
    drop(keys);
    assert_eq!(room.take_key_scratch().capacity(), 0);
    assert_eq!(
        cursor.collect::<Vec<_>>(),
        [CellWord::from(1_u64), CellWord::from(3_u64)]
    );
    let next = worker.each_key(&table, column);
    assert!(
        matches!(&next.storage,DistinctKeysStorage::Shared(shared) if shared.words.borrow().as_ptr()==original)
    );
    drop(next);
    let recycled = room.take_key_scratch();
    assert_eq!(recycled.len(), 0);
    assert_eq!(recycled.as_ptr(), original);
}
