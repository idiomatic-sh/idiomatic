//! Dedicated heap allocation budget runner for description capabilities.
#![cfg(test)]
use dhat::Alloc;
use std::io::Result;

/// Count heap activity throughout the dedicated test executable.
#[global_allocator]
static ALLOCATOR: Alloc = Alloc;

#[path = "suites/allocations.rs"]
mod suites;

fn main() -> Result<()> {
    ryo_replay::run_allocations(&[
        suites::description::allocations::ALLOCATION_CASES,
        suites::table::allocations::ALLOCATION_CASES,
    ])
}
