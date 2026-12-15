//! Isolated allocation cost of instruments.
use crate::fixtures;
#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let recorder = crate::recorder::Recorder::default();
    fixtures::run_contract_session(&recorder);
    let _profiler = dhat::Profiler::builder().testing().build();
    let before = dhat::HeapStats::get();
    {
        let _output = std::hint::black_box(recorder.snapshot());
    }
    let after = dhat::HeapStats::get();
    let blocks = after.total_blocks - before.total_blocks;
    assert!(
        (1..=6).contains(&blocks),
        "unexpected allocation count {blocks}"
    );
    assert!(after.curr_bytes <= before.curr_bytes);
}
