//! Isolated allocator checks.
#[global_allocator]
static ALLOCATOR: dhat::Alloc = dhat::Alloc;
#[path = "suites/allocations.rs"]
mod suites;
