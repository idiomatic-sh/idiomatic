//! Run each DHAT observation in a dedicated process. Even a single libtest
//! worker can race with allocations in the controller thread.
// Required so `clippy.toml`'s `allow-*-in-tests` rules apply to this integration test crate root.
#![cfg(test)]

use ryo_language as subject;

#[path = "support/tables/fake.rs"]
mod store_table;
#[path = "suites/allocations.rs"]
mod suites;

#[path = "support/catalog/builder.rs"]
mod catalog;
use catalog::catalog_shape;

/// Counts every heap allocation inside this isolated allocation test process.
#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

/// Returns total heap blocks allocated since profiler startup.
fn blocks() -> u64 {
    dhat::HeapStats::get().total_blocks
}

/// Returns currently retained heap bytes.
fn live_bytes() -> usize {
    dhat::HeapStats::get().curr_bytes
}

fn main() -> std::io::Result<()> {
    ryo_replay::run_allocations(&[
        suites::fill::allocations::ALLOCATION_CASES,
        suites::language::allocations::ALLOCATION_CASES,
    ])
}

#[path = "support/trees/builder.rs"]
mod fixture_trees;
