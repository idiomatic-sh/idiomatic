//! Lazy on-demand materialization of prefix-matched tree positions into `S::Table`.

/// Typed inputs and scratch borrowed by the physical operation.
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
