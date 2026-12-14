//! Predicate canonicalization and source-alias alpha-normalization for cross-rule CSE.

pub(crate) mod factory;
mod service;
#[cfg(test)]
mod service_test;
mod types;
