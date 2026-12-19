//! File-phase input classification, supply resolution, and tree-need derivation.

pub mod factory;
pub mod interface;
/// Input classification operations.
mod service;
#[cfg(test)]
mod service_test;
/// Classification accumulators and prepared attempt records.
pub mod types;
