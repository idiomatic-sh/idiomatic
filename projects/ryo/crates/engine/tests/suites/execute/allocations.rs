//! Allocation budget check for `ryo_engine::factory::new`.

use dhat::{HeapStats, Profiler};
use ryo_engine::execute::interface::ExecuteServicePort as _;
use ryo_engine::execute::types::FileInput;
use ryo_language::NameText;
use ryo_language::author::types::ByteSlice;
use std::hint;

/// Verify that `ExecuteService` adds zero heap allocations and retains zero bytes per file.
fn measure_execute() {
    let engine = crate::composition::engine();
    let mut scratch = engine.new_scratch();
    let input = FileInput {
        path: NameText::from("empty.txt"),
        source: ByteSlice::from(b"body".as_slice()),
    };
    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    let result = hint::black_box(engine.execute(&mut scratch, hint::black_box(input)));
    let live = HeapStats::get();
    drop(result);
    let after = HeapStats::get();
    drop(profiler);
    assert_eq!(live.total_blocks - before.total_blocks, 0);
    assert_eq!(after.curr_bytes, before.curr_bytes);
}

ryo_replay::allocation_cases! {
    fn execute_wrapper_performs_zero_heap_allocations() {
        measure_execute();
    }
}
