//! Run each DHAT observation in a dedicated process. Even a single libtest
//! worker can race with allocations in the controller thread.
// Required so `clippy.toml`'s `allow-*-in-tests` rules apply to this integration test crate root.
#![cfg(test)]
use dhat::{Alloc, HeapStats};
use ryo_language as subject;
use std::io::Result as IoResult;

#[path = "support/tables/fake.rs"]
mod store_table;
#[path = "suites/allocations.rs"]
mod suites;

#[path = "support/catalog/factory.rs"]
mod catalog;

/// Counts every heap allocation inside this isolated allocation test process.
#[global_allocator]
static ALLOC: Alloc = Alloc;

/// Returns total heap blocks allocated since profiler startup.
fn blocks() -> u64 {
    HeapStats::get().total_blocks
}

/// Returns currently retained heap bytes.
fn live_bytes() -> usize {
    HeapStats::get().curr_bytes
}

fn main() -> IoResult<()> {
    ryo_replay::run_allocations(&[
        suites::author::allocations::ALLOCATION_CASES,
        suites::connection::allocations::ALLOCATION_CASES,
        suites::rows::allocations::ALLOCATION_CASES,
        suites::frozen::allocations::ALLOCATION_CASES,
        suites::project::allocations::ALLOCATION_CASES,
        suites::walk::allocations::ALLOCATION_CASES,
    ])
}

#[path = "support/trees/factory.rs"]
mod fixture_trees;

#[path = "support/terms/factory.rs"]
mod fixture_terms;

#[path = "support/spellings/factory.rs"]
mod author_fixture;

#[path = "support/symbols/factory.rs"]
mod fixture_symbols;

#[path = "support/batch/factory.rs"]
mod sample_rows;

#[path = "support/visit/factory.rs"]
mod visit_fixture;

#[path = "support/fill/fake.rs"]
mod fill_fixture;

#[path = "support/language/fake.rs"]
mod language_fixture;

#[path = "support/numbering/factory.rs"]
mod numbering;
