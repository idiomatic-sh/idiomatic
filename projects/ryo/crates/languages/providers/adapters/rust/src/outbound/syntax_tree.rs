//! Outbound port for read-only native Rust syntax trees.

pub(crate) mod adapters;
#[cfg(test)]
pub(crate) mod fixtures;
pub(crate) mod interface;
pub(crate) mod types;
