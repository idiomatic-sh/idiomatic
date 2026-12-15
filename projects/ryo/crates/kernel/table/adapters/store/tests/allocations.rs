//! Run each DHAT observation in a fresh process without a libtest controller.
#![cfg(test)]

use ryo_store as subject;

#[path = "support/shape/builder.rs"]
mod shape_builder;
/// Allocation case groups.
#[path = "suites/allocations.rs"]
mod suites;

/// Count every allocation in the isolated process.
#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

/// Returns total heap blocks allocated since profiler startup.
fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

/// Returns total heap bytes allocated since profiler startup.
fn bytes() -> u64 {
    dhat::HeapStats::get().total_bytes
}

/// Returns currently retained heap bytes.
fn live_bytes() -> usize {
    dhat::HeapStats::get().curr_bytes
}

#[path = "support/columns/fake.rs"]
mod pool;

fn main() -> std::io::Result<()> {
    ryo_replay::run_allocations(
        suites::tables::allocations::ALLOCATION_CASES,
        std::env::args().skip(1),
    )
}
