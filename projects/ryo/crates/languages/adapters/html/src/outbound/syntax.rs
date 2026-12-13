//! The `syntax` outbound port: parser interface, factory, adapters, and test fixtures.

pub(crate) mod adapters;
pub(crate) mod composition;
pub(crate) mod factory;
#[cfg(test)]
pub(crate) mod fixtures;
pub(crate) mod interface;
pub(crate) mod types;
