//! table allocations checks.
use crate::support::tables::factory;
use crate::support::tables::fake::CountingStore;
use dhat::Profiler;
use ryo_table::table::types::CellKind;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;

/// Prepared shapes share all column metadata.
fn check_prepare_allocates_the_same_for_two_and_two_hundred_columns() {
    let _profile = Profiler::builder().testing().build();
    let mut store = CountingStore::default();
    for width in [2, 200] {
        let schema = factory::shape(&vec![CellKind::Number; width]);
        let retained = crate::live_bytes();
        let before = crate::blocks();
        let prepared = store.prepare(&schema);
        assert_eq!(crate::blocks(), before, "reference-only prepare");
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
    drop(store);
    assert_eq!(crate::live_bytes(), 0, "all table storage released");
}

ryo_replay::allocation_cases! {
    fn prepare_allocates_the_same_for_two_and_two_hundred_columns() {
        check_prepare_allocates_the_same_for_two_and_two_hundred_columns();
    }
}
