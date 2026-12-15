//! Isolated allocation cost of bind.
use crate::fixtures;
#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let loaded = fixtures::load(&fixtures::loader(instrumentation::Off));
    let binder = fixtures::binder(instrumentation::Off);
    let _profiler = dhat::Profiler::builder().testing().build();
    let before = dhat::HeapStats::get();
    {
        let _output = std::hint::black_box(fixtures::bind(&binder, &loaded.programs));
    }
    let after = dhat::HeapStats::get();
    let blocks = after.total_blocks - before.total_blocks;
    assert!(
        (1..=22).contains(&blocks),
        "unexpected allocation count {blocks}"
    );
    assert!(after.curr_bytes <= before.curr_bytes);
}
