//! table allocations checks.
use crate::support::tables::factory;
use crate::support::tables::fake::CountingStore;
use dhat::Profiler;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::types::{CellKind, CellWord};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;

/// Owned and direct filled reads need no allocation.
fn check_reading_n_cells_allocates_nothing() {
    let _profile = Profiler::builder().testing().build();
    let mut store = CountingStore::default();
    assert_eq!(
        store.snapshot(),
        [0; 6],
        "start with fresh reader and writer counters"
    );
    let schema = factory::shape(&[CellKind::Number, CellKind::Span, CellKind::Flag]);
    for count in [1000, 100_000] {
        let col: Vec<_> = (0..factory::ord(count))
            .map(|row| u64::from(row).into())
            .collect();
        let filled = factory::fill(&mut store, &schema, &[col.clone(), col.clone(), col])
            .expect("valid direct fill");
        let owned = factory::written(&mut store, &schema, count);
        for table in [&owned, &filled] {
            let retained = crate::live_bytes();
            let before = crate::blocks();
            let read = store.read(table);
            for column in 0_u32..3 {
                let cursor = read.column(column.into());
                for row in 0..factory::ord(count) {
                    let expected = CellWord::from(u64::from(row));
                    assert_eq!(read.cell(row.into(), column.into()), expected, "scalar");
                    assert_eq!(cursor.at(row.into()), expected, "cursor");
                }
            }
            assert_eq!(crate::blocks(), before, "no read allocations at {count}");
            assert_eq!(
                crate::live_bytes(),
                retained,
                "operation retains no new payload"
            );
        }
    }
}

ryo_replay::allocation_cases! {
    fn reading_n_cells_allocates_nothing() {
        check_reading_n_cells_allocates_nothing();
    }
}
