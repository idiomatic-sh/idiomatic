//! Measure heap activity during the public row writer workload.
use dhat::{HeapStats, Profiler};

/// Compare the allocator totals before and after this workload.
fn measure() {
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    crate::project::deliver_partial();
    let after = HeapStats::get();
    assert_eq!(after.total_bytes, before.total_bytes);
    assert_eq!(after.total_blocks, before.total_blocks);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert_eq!(after.curr_blocks, before.curr_blocks);
}

ryo_replay::allocation_cases! {
    fn deliver_partial_without_allocating() {
        measure();
    }
}
