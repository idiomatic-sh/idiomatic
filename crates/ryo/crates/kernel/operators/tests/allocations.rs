//! Isolated heap measurements of warm operator workers.
#![cfg(test)]

#[global_allocator]
static ALLOCATOR: dhat::Alloc = dhat::Alloc;

#[path = "support/run/builder.rs"]
mod builder;
#[path = "support/run/graph_allocations.rs"]
mod graph_allocations;
#[path = "support/run/row_allocations.rs"]
mod row_allocations;
#[path = "suites/allocations.rs"]
mod suites;
#[path = "support/tables/fake.rs"]
mod tables;
