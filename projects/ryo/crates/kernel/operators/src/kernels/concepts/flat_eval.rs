//! Flat compiled inner-loop predicate and projection evaluators for hot select loops.
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod schema;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
