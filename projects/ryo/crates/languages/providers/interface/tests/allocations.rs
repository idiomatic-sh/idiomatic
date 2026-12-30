//! Dedicated heap allocation budget runner for the language connection service.
#![cfg(test)]
use dhat::Alloc;
use std::io::Result;

/// Count heap activity throughout the dedicated test executable.
#[global_allocator]
static ALLOCATOR: Alloc = Alloc;

#[path = "suites/allocations.rs"]
mod suites;

fn main() -> Result<()> {
    ryo_replay::run_allocations(&[suites::connection::allocations::ALLOCATION_CASES])
}
