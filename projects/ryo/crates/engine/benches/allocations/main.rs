//! Dedicated heap allocation benchmark runner for `idiomatic-sh-ryo-engine`.

use self::allocations_support::WarmExecuteBundle;
use dhat::{Alloc, HeapStats, Profiler};
use std::hint;
use std::io::Result as IoResult;

/// Global heap profiler allocator for deterministic allocation measurements.
#[global_allocator]
static ALLOCATOR: Alloc = Alloc;

#[path = "../../tests/support/allocations/factory.rs"]
mod allocations_support;

/// Verify that the `ryo_engine` workflow guard and warmed real-file execution perform zero heap allocations.
fn measure_execute() {
    let WarmExecuteBundle {
        mut harness,
        empty_request,
    } = allocations_support::build_warm_execute();
    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    let outcome = hint::black_box(harness.execute_warmed(empty_request));
    let live = HeapStats::get();
    outcome.assert_expected();
    drop(outcome);
    let after = HeapStats::get();
    drop(profiler);
    let total_blocks = live.total_blocks.saturating_sub(before.total_blocks);
    let total_bytes = live.total_bytes.saturating_sub(before.total_bytes);
    let max_bytes = live.max_bytes.saturating_sub(before.curr_bytes);
    assert_eq!(
        total_blocks, 0_u64,
        "engine workflow guard and warmed execution must perform zero heap allocations"
    );
    assert_eq!(
        after.curr_bytes, before.curr_bytes,
        "engine workflow guard and warmed execution must retain zero live heap bytes"
    );
    ryo_replay::emit_allocation_sample("execute", max_bytes, total_blocks, total_bytes);
}

ryo_replay::allocation_cases! {
    fn warmed_real_file_execution_performs_zero_heap_allocations() {
        measure_execute();
    }
}

fn main() -> IoResult<()> {
    ryo_replay::run_allocations(&[ALLOCATION_CASES])
}
