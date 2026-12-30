//! Structural match syntax, retained through planning.
pub mod concepts;
mod constants;
pub(crate) mod factory;
pub mod interface;
mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
