//! Run each process-wide DHAT measurement without a concurrent libtest controller.
#![cfg(test)]
use dhat::{Alloc, HeapStats};
use ryo_table as subject;
use std::io::Result;

#[path = "suites/allocations.rs"]
mod suites;
mod support;

/// Record heap activity for this process.
#[global_allocator]
static ALLOC: Alloc = Alloc;

/// Total allocations since the profiler started.
fn blocks() -> u64 {
    HeapStats::get().total_blocks
}

/// Heap bytes currently held by the workload.
fn live_bytes() -> usize {
    HeapStats::get().curr_bytes
}

fn main() -> Result<()> {
    ryo_replay::run_allocations(&[
        suites::row_key::allocations::ALLOCATION_CASES,
        suites::row_lookup::allocations::ALLOCATION_CASES,
        suites::store_factory::allocations::ALLOCATION_CASES,
        suites::table::allocations::ALLOCATION_CASES,
        suites::table_crossing::allocations::ALLOCATION_CASES,
        suites::table_fill::allocations::ALLOCATION_CASES,
        suites::table_handoff::allocations::ALLOCATION_CASES,
        suites::table_interface::allocations::ALLOCATION_CASES,
        suites::table_population::allocations::ALLOCATION_CASES,
        suites::table_projection::allocations::ALLOCATION_CASES,
    ])
}
