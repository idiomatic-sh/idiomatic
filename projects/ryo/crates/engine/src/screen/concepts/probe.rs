//! Fact probing, lazy value-to-position indexing, and cached pattern probes.

pub(crate) mod factory;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
