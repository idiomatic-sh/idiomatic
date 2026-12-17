//! Isolated allocation cost of instruments.
use crate::fixtures;
use crate::recorder::Recorder;
use dhat::HeapStats;
use dhat::Profiler;

#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let recorder = Recorder::default();
    fixtures::run_contract_session(&recorder);
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let _output = std::hint::black_box(recorder.snapshot());
    }
    let after = HeapStats::get();
    let blocks = after.total_blocks - before.total_blocks;
    assert!(
        (1..=6).contains(&blocks),
        "unexpected allocation count {blocks}"
    );
    assert!(after.curr_bytes <= before.curr_bytes);
}
