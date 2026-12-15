//! Marking passes over expanded plan steps.

pub(crate) mod concepts;
/// Column and counter spellings owned by the marking passes.
pub(crate) mod constants;
pub(crate) mod factory;
/// The marking contract.
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
