//! Measure borrowed columns and lookup operations independently.
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_relations::catalog::interface::CatalogServicePort as _;

/// A transient block or a change in retained storage fails the observed workload.
fn check_heap(workload: fn()) {
    let before = HeapStats::get();
    workload();
    let after = HeapStats::get();
    assert_eq!(before.total_blocks, after.total_blocks);
    assert_eq!(before.total_bytes, after.total_bytes);
    assert_eq!(before.curr_blocks, after.curr_blocks);
    assert_eq!(before.curr_bytes, after.curr_bytes);
}

/// Ensure both cold operations allocate nothing, then calibrate with a live byte.
fn measure_catalog() {
    let _profiler = Profiler::builder().testing().build();
    let mut observed = 0_usize;
    crate::catalog::catalog_workloads(|workload| {
        check_heap(workload);
        observed += 1;
    });
    assert_eq!(observed, 2, "the heap probe must run both operations");
    let catalog = crate::composition::catalog(Off);
    let reader = crate::composition::catalog(Off);
    for &relation in catalog.all() {
        let first = std::hint::black_box(catalog.columns(relation));
        assert!(std::ptr::eq(first, catalog.columns(relation)));
        assert_eq!(first, reader.columns(relation));
    }

    let before = HeapStats::get();
    let control = std::hint::black_box(Box::new(1_u8));
    let live = HeapStats::get();
    drop(control);
    let released = HeapStats::get();
    assert_eq!(live.total_blocks - before.total_blocks, 1);
    assert_eq!(live.curr_bytes - before.curr_bytes, 1);
    assert_eq!(released.total_blocks, live.total_blocks);
    assert_eq!(released.curr_bytes, before.curr_bytes);
    assert_eq!(released.curr_blocks, before.curr_blocks);
}

ryo_replay::allocation_cases! {
    fn columns_answer_a_static_slice() {
        measure_catalog();
    }
}
