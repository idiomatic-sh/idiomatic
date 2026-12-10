//! The `corpus` outbound port: lists, reads, stats, and observes repository source files.

pub(crate) mod adapters;
pub mod constants;
pub mod errors;
pub mod factory;
pub mod interface;
pub mod types;

#[cfg(test)]
pub(crate) mod fixtures;
