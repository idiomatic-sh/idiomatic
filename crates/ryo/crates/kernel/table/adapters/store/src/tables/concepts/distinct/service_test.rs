//! Unit tests for `distinct` row deduplication and `DistinctKeys` iteration.

use super::service::{distinct_keys_for, distinct_table};
use crate::column_pool::service::ColumnPoolService;
use crate::tables::concepts::worker_room::types::WorkerRoom;
use crate::tables::concepts::worker_table::service::{from_owned, table_rows};
use crate::tables::types_test::test_shape;
use instrumentation::Off;
use ryo_table::{CellKind, CellWord, ColumnNumber, RowCount};
use std::rc::Rc;

#[test]
fn distinct_table_and_keys_deduplicate_in_order() {
    let shape = test_shape(&[("k", CellKind::Number)]);
    let pool = ColumnPoolService::new(Off);
    let room = Rc::new(WorkerRoom::default());
    let table = from_owned(
        shape,
        RowCount::from(4),
        vec![vec![
            CellWord::from(9_u64),
            CellWord::from(2_u64),
            CellWord::from(9_u64),
            CellWord::from(5_u64),
        ]],
        pool.clone(),
        Off,
        Rc::clone(&room),
    );
    let keys: Vec<CellWord> = distinct_keys_for(&table, ColumnNumber::from(0), &room).collect();
    assert_eq!(
        keys,
        vec![
            CellWord::from(2_u64),
            CellWord::from(5_u64),
            CellWord::from(9_u64),
        ]
    );
    let deduped = distinct_table(table, &pool, &Off, &room);
    assert_eq!(table_rows(&deduped), RowCount::from(3));
}
