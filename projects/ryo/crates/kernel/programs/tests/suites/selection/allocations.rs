//! Isolated allocation cost of selection.
use crate::fixtures;
use ryo_programs::selection::interface::SelectionServicePort as _;
#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let parts = fixtures::loader_parts(instrumentation::Off);
    let _profiler = dhat::Profiler::builder().testing().build();
    let before = dhat::HeapStats::get();
    {
        let _output = std::hint::black_box(ryo_programs::factory::new(parts).loader());
    }
    let after = dhat::HeapStats::get();
    let blocks = after.total_blocks - before.total_blocks;
    assert_eq!(blocks, 0);
    assert!(after.curr_bytes <= before.curr_bytes);
}

/// A cold recording kit grows its event log once for the enter/leave pair.
#[test]
fn recording_allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::recording_allocation_budget")) {
        return;
    }
    let recorder = crate::recorder::Recorder::default();
    let parts = fixtures::loader_parts(recorder.clone());
    let _profiler = dhat::Profiler::builder().testing().build();
    let before = dhat::HeapStats::get();
    {
        let _output = std::hint::black_box(ryo_programs::factory::new(parts).loader());
    }
    let after = dhat::HeapStats::get();
    assert_eq!(after.total_blocks - before.total_blocks, 1);
    assert_eq!(recorder.snapshot().len(), 2);
    drop(recorder);
    assert!(dhat::HeapStats::get().curr_bytes <= before.curr_bytes);
}
