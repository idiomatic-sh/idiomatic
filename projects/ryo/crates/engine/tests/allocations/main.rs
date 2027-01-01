//! Dedicated heap allocation budget runner for `idiomatic-sh-ryo-engine`.
#![cfg(test)]

use self::allocations_support::WarmExecuteBundle;
use dhat::{Alloc, HeapStats, Profiler};
use std::hint;
use std::io::{self, Result as IoResult, Write as _};

/// Global heap profiler allocator for deterministic allocation checks.
#[global_allocator]
static ALLOCATOR: Alloc = Alloc;

#[path = "../support/allocations/factory.rs"]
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
    let max_bytes = live.max_bytes.saturating_sub(before.curr_bytes);
    assert_eq!(
        total_blocks, 0_u64,
        "engine workflow guard and warmed execution must perform zero heap allocations"
    );
    assert_eq!(
        after.curr_bytes, before.curr_bytes,
        "engine workflow guard and warmed execution must retain zero live heap bytes"
    );
    drop(writeln!(
        io::stdout(),
        "RYO_DHAT_BMF\texecute\tmax-bytes={max_bytes}\ttotal-blocks={total_blocks}"
    ));
}

ryo_replay::allocation_cases! {
    fn warmed_real_file_execution_performs_zero_heap_allocations() {
        measure_execute();
    }
}

fn main() -> IoResult<()> {
    ryo_replay::run_allocations(&[ALLOCATION_CASES])
}
