//! Dedicated heap allocation benchmark runner for `idiomatic-sh-ryo-plan`.

use dhat::Alloc;
use std::io::Result;

/// Count heap activity throughout the dedicated benchmark executable.
#[global_allocator]
static ALLOCATOR: Alloc = Alloc;

mod suites;

fn main() -> Result<()> {
    ryo_replay::run_allocations(&[
        suites::pattern_lower::ALLOCATION_CASES,
        suites::pattern_plan::ALLOCATION_CASES,
        suites::query_builder::ALLOCATION_CASES,
        suites::select::ALLOCATION_CASES,
    ])
}
