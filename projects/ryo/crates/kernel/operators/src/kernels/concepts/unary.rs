//! Execute unary projection, aggregation, text, and syntax-rendering kernels.
pub mod factory;
/// Typed inputs and scratch borrowed by the physical operation.
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
