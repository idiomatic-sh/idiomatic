//! table allocations checks.
use crate::blocks;
use crate::support::tables::builder::*;
use crate::support::tables::fake::CountingStore;
use ryo_table::{table::types::CellKind, worker_tables::interface::WorkerTablesServicePort as _};

/// Prepared shapes share all column metadata.
#[test]
fn prepare_allocates_the_same_for_two_and_two_hundred_columns() {
    if !crate::isolated(concat!(
        module_path!(),
        "::",
        stringify!(prepare_allocates_the_same_for_two_and_two_hundred_columns)
    )) {
        return;
    }
    let _profile = dhat::Profiler::builder().testing().build();
    let mut store = CountingStore::default();
    for width in [2, 200] {
        let schema = shape(&vec![CellKind::Number; width]);
        let retained = crate::live_bytes();
        let before = blocks();
        let prepared = store.prepare(&schema);
        assert_eq!(blocks(), before, "reference-only prepare");
        assert_eq!(
            crate::live_bytes(),
            retained,
            "operation retains no new payload"
        );
        assert!(
            std::ptr::eq(schema.as_ref(), prepared.as_ref()),
            "shared metadata"
        );
    }
}
