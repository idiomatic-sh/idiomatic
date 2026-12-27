//! Vocabulary-bound structural plans.
pub(crate) mod concepts;
mod constants;
pub(crate) mod factory;
pub mod interface;
pub(crate) mod schema;
#[cfg(test)]
mod schema_test;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub mod types;
