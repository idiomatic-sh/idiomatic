//! Dedicated heap allocation budget runner for structural plan lowering.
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
        suites::pattern_plan::allocations::ALLOCATION_CASES,
        suites::pattern_lower::allocations::ALLOCATION_CASES,
        suites::compare_plan::allocations::ALLOCATION_CASES,
        suites::query_builder::allocations::ALLOCATION_CASES,
    ])
}
