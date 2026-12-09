//! Request admission: host relation validation, compatible-group partitioning, observation
//! compatibility resolution, parameter typing, and rule refusal classification.

pub mod errors;
pub mod service;
pub mod types;

#[cfg(test)]
mod service_test;
