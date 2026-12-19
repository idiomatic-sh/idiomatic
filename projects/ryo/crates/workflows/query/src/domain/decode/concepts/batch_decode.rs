//! Pure batched decoding of per-file `RuleOutcome` and cross-file `CrossFileAnswer` tables.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
