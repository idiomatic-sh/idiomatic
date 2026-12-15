//! Isolated allocation cost of load.
use crate::fixtures;
use dhat::{HeapStats, Profiler};
use instrumentation::Off;

#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let service = fixtures::loader(Off);
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let _output = std::hint::black_box(fixtures::load(&service));
    }
    let after = HeapStats::get();
    let blocks = after.total_blocks - before.total_blocks;
    assert!(
        (1..=102).contains(&blocks),
        "unexpected allocation count {blocks}"
    );
    assert!(after.curr_bytes <= before.curr_bytes);
}
