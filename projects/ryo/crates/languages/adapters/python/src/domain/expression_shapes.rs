//! Canonical parsed expression identity, independent of bindings and runtime evaluation.
pub(crate) mod constants;
pub(crate) mod interface;
pub(crate) mod service;

#[cfg(test)]
mod service_test;
