//! Evaluate a demanded operator node and pull upstream producers on first use.
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
