//! Load-time admission flags and reverse reachability coverage.
pub(crate) mod factory;
pub(crate) mod interface;

/// Admission and coverage derivation operations.
mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
