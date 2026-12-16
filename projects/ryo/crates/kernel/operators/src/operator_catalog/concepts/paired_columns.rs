//! Resolve authored column names and output schemas for catalog items.
pub mod factory;
pub mod interface;
pub(crate) mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
pub(crate) mod service_test;
