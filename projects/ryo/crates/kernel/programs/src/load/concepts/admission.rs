//! Load-time admission flags and reverse reachability coverage.
pub mod factory;
pub mod interface;

/// Admission and coverage derivation operations.
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
