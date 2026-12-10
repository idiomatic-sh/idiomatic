//! The `manifest_reading` port.

pub(crate) mod adapters;
pub(crate) mod errors;
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod types;

#[cfg(test)]
pub(crate) mod fixtures;
