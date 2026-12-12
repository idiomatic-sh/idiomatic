//! Predicate canonicalization and source-alias alpha-normalization for cross-rule CSE.

pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
