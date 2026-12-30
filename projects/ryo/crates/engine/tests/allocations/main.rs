//! Dedicated heap allocation budget runner for `idiomatic-sh-ryo-engine`.
#![cfg(test)]

use dhat::{Alloc, HeapStats, Profiler};
use instrumentation::Off;
use ryo_engine::inbound::use_cases::query::errors::QueryError;
use ryo_engine::inbound::use_cases::query::interface::QueryUseCase as _;
use std::hint;
use std::io::{self, Result as IoResult, Write as _};

/// Global heap profiler allocator for deterministic allocation checks.
#[global_allocator]
static ALLOCATOR: Alloc = Alloc;

#[path = "../support/runtime/factory.rs"]
mod runtime;

/// Verify that rejecting an empty batch performs zero heap allocations and retains zero bytes.
fn measure_execute() {
    let workflow = match runtime::workflow_with(Off) {
        Ok(workflow) => workflow,
        Err(err) => panic!("workflow setup failed: {err}"),
    };
    let pack = match runtime::compile_stub_pack(&workflow) {
        Ok(pack) => pack,
        Err(err) => panic!("compile_stub_pack failed: {err}"),
    };
    let warmed = match workflow.query(runtime::profiled_request(pack.clone())) {
        Ok(report) => report,
        Err(err) => panic!("profiled warmup failed: {err}"),
    };
    assert_eq!(warmed.files.len(), 1);
    let request = runtime::empty_request(pack);
    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    let result = hint::black_box(workflow.query(hint::black_box(request)));
    let live = HeapStats::get();
    assert_eq!(result, Err(QueryError::EmptyFiles));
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
    fn empty_batch_guard_performs_zero_heap_allocations() {
        measure_execute();
    }
}

fn main() -> IoResult<()> {
    ryo_replay::run_allocations(&[ALLOCATION_CASES])
}
