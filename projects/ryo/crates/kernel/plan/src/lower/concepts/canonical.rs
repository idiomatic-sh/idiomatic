//! Predicate canonicalization and source-alias alpha-normalization for cross-rule CSE.

pub(crate) mod factory;
pub(crate) mod interface;
mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
mod service_test;
mod types;
