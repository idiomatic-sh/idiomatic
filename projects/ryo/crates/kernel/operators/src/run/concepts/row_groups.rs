//! Hash-indexed row groups and distinct-row tracking for table projections.
pub mod factory;
pub mod interface;
pub mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
pub(crate) mod service_test;
