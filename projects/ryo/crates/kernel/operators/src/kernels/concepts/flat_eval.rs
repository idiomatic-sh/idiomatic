//! Flat compiled inner-loop predicate and projection evaluators for hot select loops.
pub mod factory;
pub mod interface;
pub mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
pub(crate) mod service_test;
