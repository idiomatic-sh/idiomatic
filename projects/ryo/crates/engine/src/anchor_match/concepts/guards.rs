//! Candidate comparisons on source coordinates and materialized facts.
pub mod factory;
pub mod interface;
mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
mod service_test;
