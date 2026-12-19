//! The `corpus` outbound port: lists, reads, stats, and observes repository source files.

pub(crate) mod adapters;
pub(crate) mod constants;
pub(crate) mod errors;
pub(crate) mod interface;
pub(crate) mod types;

#[cfg(test)]
pub(crate) mod fixtures;
