//! Pre-parse file screening and post-parse active-table preparation concept.

pub(crate) mod constants;
pub mod factory;
pub mod interface;
mod service;
pub mod types;

#[cfg(test)]
mod service_test;
