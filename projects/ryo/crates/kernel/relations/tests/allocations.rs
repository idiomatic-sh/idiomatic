//! The result channel of even a single-worker libtest run can allocate concurrently
//! with DHAT. Run the contract workloads in this process without a harness thread.
#![cfg(test)]

/// Count heap activity throughout the dedicated test executable.
#[global_allocator]
static ALLOCATOR: dhat::Alloc = dhat::Alloc;
#[path = "support/catalog/builder.rs"]
mod catalog;
#[path = "suites/allocations.rs"]
mod suites;

fn main() -> std::io::Result<()> {
    ryo_replay::run_allocations(&[suites::catalog::allocations::ALLOCATION_CASES])
}
