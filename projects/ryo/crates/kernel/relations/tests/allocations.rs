//! The result channel of even a single-worker libtest run can allocate concurrently
//! with DHAT. Run the contract workloads in this process without a harness thread.
#![cfg(test)]
use dhat::Alloc;
use std::io::Result;

/// Count heap activity throughout the dedicated test executable.
#[global_allocator]
static ALLOCATOR: Alloc = Alloc;
#[path = "support/catalog/builder.rs"]
mod catalog;
#[path = "suites/allocations.rs"]
mod suites;

fn main() -> Result<()> {
    ryo_replay::run_allocations(&[
        suites::terms::allocations::ALLOCATION_CASES,
        suites::description::allocations::ALLOCATION_CASES,
        suites::catalog::allocations::ALLOCATION_CASES,
    ])
}
