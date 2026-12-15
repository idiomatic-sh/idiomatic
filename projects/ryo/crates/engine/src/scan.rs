//! Per-file scanning: call preparation, worker setup, screening pass orchestration,
//! lazy/eager relation filling, answer publication, partial completeness, and cross-file carry.

pub mod concepts;
pub mod constants;
pub mod errors;
#[cfg(test)]
mod errors_test;
pub(crate) mod factory;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
pub(crate) mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
