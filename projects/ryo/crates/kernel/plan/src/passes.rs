//! Marking passes over expanded plan steps.

pub mod concepts;
/// Column and counter spellings owned by the marking passes.
pub(crate) mod constants;
pub mod factory;
/// The marking contract.
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
