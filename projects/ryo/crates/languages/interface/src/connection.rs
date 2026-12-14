//! Shared language connection contracts, types, errors, and subconcepts.

pub mod concepts;
pub mod constants;
pub mod errors;
pub(crate) mod factory;
pub mod interface;
pub mod service;
#[cfg(test)]
pub(crate) mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
