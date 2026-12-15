//! Resolve frame inputs, primary sources, and lent relation tables during evaluation.
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
