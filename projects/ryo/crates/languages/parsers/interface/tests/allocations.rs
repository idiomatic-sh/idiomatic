//! Dedicated heap allocation budget runner for `idiomatic-sh-ryo-parser`.
#![cfg(test)]
use dhat::Alloc;
use std::io::Result;

/// Count heap activity throughout the dedicated allocation test executable.
#[global_allocator]
static ALLOCATOR: Alloc = Alloc;

#[path = "suites/allocations.rs"]
mod suites;

fn main() -> Result<()> {
    ryo_replay::run_allocations(&[
        suites::verification::allocations::ALLOCATION_CASES,
        suites::draft::allocations::ALLOCATION_CASES,
        suites::tree::allocations::ALLOCATION_CASES,
        suites::walk::allocations::ALLOCATION_CASES,
    ])
}
