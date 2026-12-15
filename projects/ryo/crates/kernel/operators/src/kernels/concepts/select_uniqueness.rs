//! Static per-file key-uniqueness and join-witness analysis for `Select` multiplicity elision.
pub mod factory;
pub mod interface;
pub(crate) mod schema;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
