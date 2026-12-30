//! Outbound content-addressed warm-cache port and adapters.

pub(crate) mod adapters;
pub(crate) mod constants;
pub(crate) mod errors;
pub(crate) mod interface;
pub(crate) mod types;

#[cfg(test)]
pub(crate) mod fixtures;
