//! Cross-rule multi-query CSE: predicate canonicalization, alpha-equivalence, and scan widening.

pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
