//! Internal sub-concept owning branch grafting and fluent `Branch` / `WrapperStep` builders.

/// Construct the profiled `BranchServicePort` implementation.
pub mod factory;
/// Internal branch grafting contract.
pub mod interface;
mod service;

#[cfg(test)]
mod service_test;
