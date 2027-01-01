//! Internal sub-concept lowering flat selector arenas into canonical query plans.

/// Construct the profiled `LowerServicePort` implementation.
pub mod factory;
/// Internal lowering contract.
pub mod interface;
mod service;
mod types;

#[cfg(test)]
mod service_test;
