//! Lowering of `join(...)` sugar calls into two-source `Select` steps.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
