//! Shared language connection contracts, types, errors, and subconcepts.

pub mod concepts;
pub(crate) mod constants;
pub mod errors;
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
pub(crate) mod types_test;
