//! Cross-rule multi-query CSE: predicate canonicalization, alpha-equivalence, and scan widening.

mod service;
#[cfg(test)]
mod service_test;
pub mod types;

pub mod factory;
pub mod interface;
