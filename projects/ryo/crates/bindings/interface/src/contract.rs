//! Reusable behavioral contract harness for `QueryBindingServicePort` adapters.

/// Composition entry point executing binding contract checks.
pub mod connections;
/// Named fixture constants for binding contract checks.
pub mod constants;
/// Shared verification implementation for binding contract checks.
pub mod service;
/// Passive contract verifier handle.
pub mod types;

#[cfg(test)]
mod service_test;
