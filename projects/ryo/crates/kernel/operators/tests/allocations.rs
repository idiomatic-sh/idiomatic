//! Dedicated heap allocation budget runner for direct-match and walk-runner services.
#![cfg(test)]

use dhat::Alloc;
use std::io::Result;

/// Count heap activity throughout the dedicated test executable.
#[global_allocator]
static ALLOCATOR: Alloc = Alloc;

#[path = "support/composition/factory.rs"]
mod composition;
#[path = "suites/allocations.rs"]
mod suites;

fn main() -> Result<()> {
    ryo_replay::run_allocations(&[
        suites::compare::allocations::ALLOCATION_CASES,
        suites::direct_match::allocations::ALLOCATION_CASES,
        suites::flat_tree_validator::allocations::ALLOCATION_CASES,
        suites::lexical_scope::allocations::ALLOCATION_CASES,
        suites::walk_runner::allocations::ALLOCATION_CASES,
    ])
}
