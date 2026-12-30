//! Dedicated allocation test executable for `idiomatic-sh-ryo-table`.
#![cfg(test)]

use dhat::Alloc;
use std::io::Result;

/// Global heap profiler allocator for deterministic allocation checks.
#[global_allocator]
static ALLOCATOR: Alloc = Alloc;

#[path = "suites/allocations.rs"]
mod suites;

fn main() -> Result<()> {
    ryo_replay::run_allocations(&[suites::table::allocations::ALLOCATION_CASES])
}
