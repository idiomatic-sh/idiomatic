//! Isolated allocation guarantees for the packed dictionary.
#![cfg(test)]
#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

#[path = "suites/allocations.rs"]
mod suites;
