//! Pure batched decoding of per-file `RuleOutcome` and cross-file `CrossFileAnswer` tables.

pub mod factory;
pub mod interface;
mod service;
pub mod types;

#[cfg(test)]
mod service_test;
