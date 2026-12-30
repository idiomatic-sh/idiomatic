//! Reusable parser contract verification harness enforcing O(1) call-stack safety,
//! flat-tree invariants, bounded storage reuse, malformed resilience, and deterministic parsing.

pub mod connections;
pub mod constants;
pub mod errors;
pub mod service;
pub mod types;

#[cfg(test)]
mod service_test;
