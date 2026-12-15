//! table allocations checks.
use crate::blocks;
use crate::support::tables::builder::*;
use crate::support::tables::fake::CountingStore;
use ryo_table::{
    column_read::interface::ColumnReadServicePort as _,
    stored_read::interface::StoredReadServicePort as _, table::types::CellKind,
    table::types::CellWord, table_columns::interface::TableColumnsServicePort as _,
    worker_tables::interface::WorkerTablesServicePort as _,
};

/// Owned and direct filled reads need no allocation.
#[test]
fn reading_n_cells_allocates_nothing() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(reading_n_cells_allocates_nothing)
    )) {
        return;
    }
    let _profile = dhat::Profiler::builder().testing().build();
    let mut store = CountingStore::default();
    assert_eq!(
        store.snapshot(),
        [0; 6],
        "start with fresh reader and writer counters"
    );
    let schema = shape(&[CellKind::Number, CellKind::Span, CellKind::Flag]);
    for count in [1000, 100_000] {
        let col: Vec<_> = (0..ord(count)).map(|row| u64::from(row).into()).collect();
        let filled =
            fill(&mut store, &schema, &[col.clone(), col.clone(), col]).expect("valid direct fill");
        let owned = written(&mut store, &schema, count);
        for table in [&owned, &filled] {
            let retained = crate::live_bytes();
            let before = blocks();
            let read = store.read(table);
            for column in 0_u32..3 {
                let cursor = read.column(column.into());
                for row in 0..ord(count) {
                    let expected = CellWord::from(u64::from(row));
                    assert_eq!(read.cell(row.into(), column.into()), expected, "scalar");
                    assert_eq!(cursor.at(row.into()), expected, "cursor");
                }
            }
            assert_eq!(blocks(), before, "no read allocations at {count}");
            assert_eq!(
                crate::live_bytes(),
                retained,
                "operation retains no new payload"
            );
        }
    }
}
