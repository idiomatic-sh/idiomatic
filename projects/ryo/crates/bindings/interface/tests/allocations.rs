//! Dedicated heap allocation budget runner for the binding request validation service.
#![cfg(test)]

use dhat::Alloc;
use std::io::Result;

/// Count heap activity throughout the dedicated test executable.
#[global_allocator]
static ALLOCATOR: Alloc = Alloc;

#[path = "suites/allocations.rs"]
mod suites;

fn main() -> Result<()> {
    ryo_replay::run_allocations(&[suites::validation::allocations::ALLOCATION_CASES])
}
