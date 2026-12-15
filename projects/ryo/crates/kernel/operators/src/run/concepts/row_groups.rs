//! Hash-indexed row groups and distinct-row tracking for table projections.
pub(crate) mod interface;
pub(crate) mod schema;
#[cfg(test)]
mod schema_test;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
