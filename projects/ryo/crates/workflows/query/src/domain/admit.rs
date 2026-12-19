//! Request admission: host relation validation, compatible-group partitioning, observation
//! compatibility resolution, parameter typing, and rule refusal classification.

mod constants;
pub(crate) mod errors;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
