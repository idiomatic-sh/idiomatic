//! Enforce the run's resident-memory cap before each cross-file rule.

mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
