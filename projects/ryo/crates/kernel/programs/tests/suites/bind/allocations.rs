//! Isolated allocation cost of bind.
use crate::fixtures;
use dhat::HeapStats;
use dhat::Profiler;
use instrumentation::Off;

#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let loaded = fixtures::load(&fixtures::loader(Off));
    let binder = fixtures::binder(Off);
    // Both bindings are ordinary. No file-slice cache should survive publication.
    let bind = fixtures::prepare_bind(&binder, &loaded.programs);
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let _output = std::hint::black_box(bind());
    }
    let after = HeapStats::get();
    let blocks = after.total_blocks - before.total_blocks;
    assert!(
        (1..=21).contains(&blocks),
        "unexpected allocation count {blocks}"
    );
    assert!(after.curr_bytes <= before.curr_bytes);
}
