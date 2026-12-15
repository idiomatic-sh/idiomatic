//! Isolated allocation cost of load.
use crate::fixtures;
#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let service = fixtures::loader(instrumentation::Off);
    let _profiler = dhat::Profiler::builder().testing().build();
    let before = dhat::HeapStats::get();
    {
        let _output = std::hint::black_box(fixtures::load(&service));
    }
    let after = dhat::HeapStats::get();
    let blocks = after.total_blocks - before.total_blocks;
    assert!(
        (1..=102).contains(&blocks),
        "unexpected allocation count {blocks}"
    );
    assert!(after.curr_bytes <= before.curr_bytes);
}
