//! Allocation budget check for `ryo_engine::factory::new`.

use dhat::{HeapStats, Profiler};
use ryo_engine::execute::types::FileInput;
use ryo_language::NameText;
use ryo_language::author::types::ByteSlice;
use std::hint;
use std::io::{self, Write as _};

/// Verify that `ExecuteService` adds zero heap allocations and retains zero bytes per file.
fn measure_execute() {
    let mut engine = crate::composition::engine();
    let input = FileInput {
        path: NameText::from("empty.txt"),
        source: ByteSlice::from(b"body".as_slice()),
    };
    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    let result = hint::black_box(crate::composition::run_quiet(
        &mut engine,
        hint::black_box(input),
    ));
    let live = HeapStats::get();
    drop(result);
    let after = HeapStats::get();
    drop(profiler);
    let total_blocks = live.total_blocks.saturating_sub(before.total_blocks);
    let max_bytes = live.max_bytes.saturating_sub(before.curr_bytes);
    assert_eq!(total_blocks, 0);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    drop(writeln!(
        io::stdout(),
        "RYO_DHAT_BMF\texecute\tmax-bytes={max_bytes}\ttotal-blocks={total_blocks}"
    ));
}

ryo_replay::allocation_cases! {
    fn execute_wrapper_performs_zero_heap_allocations() {
        measure_execute();
    }
}
