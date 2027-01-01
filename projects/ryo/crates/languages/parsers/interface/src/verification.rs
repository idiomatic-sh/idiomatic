//! Reusable parser contract verification harness enforcing O(1) call-stack safety,
//! flat-tree invariants, bounded storage reuse, malformed resilience, and deterministic parsing.

mod constants;
pub mod errors;
pub(crate) mod factory;
pub mod interface;
pub mod schema;
mod service;
pub mod types;

#[cfg(test)]
mod errors_test;
#[cfg(test)]
mod schema_test;
#[cfg(test)]
mod service_test;
