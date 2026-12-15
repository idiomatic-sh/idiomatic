//! Lowering of `join(...)` sugar calls into two-source `Select` steps.

pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
