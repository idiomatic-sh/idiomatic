//! Bind a candidate source once and advance its row tuples.
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod schema;
mod service;
#[cfg(test)]
mod service_test;
mod types;
