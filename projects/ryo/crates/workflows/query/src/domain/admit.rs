//! Request admission: host relation validation, compatible-group partitioning, observation
//! compatibility resolution, parameter typing, and rule refusal classification.

mod constants;
pub mod errors;
pub mod factory;
pub mod interface;
mod service;
pub mod types;

#[cfg(test)]
mod service_test;
