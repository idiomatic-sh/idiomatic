//! Execute unary projection, aggregation, text, and syntax-rendering kernels.
pub(crate) mod factory;
/// Typed inputs and scratch borrowed by the physical operation.
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
