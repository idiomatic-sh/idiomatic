//! Isolated heap measurements of checked standalone bundle construction.
#![cfg(test)]

#[global_allocator]
static ALLOCATOR: dhat::Alloc = dhat::Alloc;

#[path = "suites/allocations.rs"]
mod suites;
