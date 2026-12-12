//! Static per-file key-uniqueness and join-witness analysis for `Select` multiplicity elision.
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
