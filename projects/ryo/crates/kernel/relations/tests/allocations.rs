//! The result channel of even a single-worker libtest run can allocate concurrently
//! with DHAT. Run the contract workloads in this process without a harness thread.
#![cfg(test)]
use dhat::Alloc;
use std::io::Result;

/// Count heap activity throughout the dedicated test executable.
#[global_allocator]
static ALLOCATOR: Alloc = Alloc;
/// Assemble the production graph for this external caller.
#[path = "support/composition/builder.rs"]
mod composition;

#[path = "support/catalog/builder.rs"]
mod catalog;
#[path = "support/project/builder.rs"]
mod project;
#[path = "suites/allocations.rs"]
mod suites;

fn main() -> Result<()> {
    ryo_replay::run_allocations(&[
        suites::catalog::allocations::ALLOCATION_CASES,
        suites::description::allocations::ALLOCATION_CASES,
        suites::terms::allocations::ALLOCATION_CASES,
        suites::cells::allocations::ALLOCATION_CASES,
        suites::form::allocations::ALLOCATION_CASES,
        suites::row_writer::allocations::ALLOCATION_CASES,
    ])
}
