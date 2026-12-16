//! Bind a candidate source once and advance its row tuples.
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
mod service_test;
mod types;
