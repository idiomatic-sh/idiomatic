//! Isolated allocation cost of selection.
use crate::fixtures;
use crate::recorder::Recorder;
use dhat::HeapStats;
use dhat::Profiler;
use instrumentation::Off;
use ryo_programs::selection::interface::SelectionServicePort as _;

#[test]
fn allocation_budget() {
    if !crate::isolated(concat!(module_path!(), "::allocation_budget")) {
        return;
    }
    let parts = fixtures::loader_parts(Off);
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let _output = std::hint::black_box(crate::composition::load(parts).loader());
    }
    let after = HeapStats::get();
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
    let recorder = Recorder::default();
    // Initialize the platform mutex while leaving the event vector cold.
    assert_eq!(recorder.snapshot(), []);
    let parts = fixtures::loader_parts(recorder.clone());
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let _output = std::hint::black_box(crate::composition::load(parts).loader());
    }
    let after = HeapStats::get();
    assert_eq!(after.total_blocks - before.total_blocks, 1);
    assert_eq!(recorder.snapshot().len(), 2);
    drop(recorder);
    assert!(HeapStats::get().curr_bytes <= before.curr_bytes);
}
