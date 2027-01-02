//! Dedicated heap allocation benchmark runner for direct-match, compare, and walk-runner services.

use dhat::Alloc;
use std::io::Result;

/// Count heap activity throughout the dedicated benchmark executable.
#[global_allocator]
static ALLOCATOR: Alloc = Alloc;

#[path = "../../tests/support/composition/factory.rs"]
mod composition;
mod suites;

fn main() -> Result<()> {
    ryo_replay::run_allocations(&[
        suites::compare::ALLOCATION_CASES,
        suites::direct_match::ALLOCATION_CASES,
        suites::walk_runner::ALLOCATION_CASES,
    ])
}
