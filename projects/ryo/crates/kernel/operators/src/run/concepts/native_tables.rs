//! Materialize projected native tree relations directly into worker tables.
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod schema;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
