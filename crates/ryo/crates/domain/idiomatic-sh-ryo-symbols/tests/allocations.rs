//! Isolated allocation guarantees for the packed dictionary.

#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;

#[path = "suites/intern/allocations.rs"]
mod intern;
