//! Per-file lend completeness, field vocabulary refresh, group partitioning, and position-word projection.

pub mod factory;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
