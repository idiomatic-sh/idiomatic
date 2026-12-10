//! The `query_headings` port.

pub(crate) mod adapters;
pub mod constants;
pub mod errors;
pub mod factory;
pub mod interface;
pub mod types;

#[cfg(test)]
pub(crate) mod fixtures;
