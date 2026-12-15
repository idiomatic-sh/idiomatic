//! Materialize projected native tree relations directly into worker tables.
pub mod factory;
pub mod interface;
pub mod schema;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
