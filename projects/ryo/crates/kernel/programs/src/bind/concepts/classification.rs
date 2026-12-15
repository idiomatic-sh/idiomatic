//! File-phase input classification, supply resolution, and tree-need derivation.

pub(crate) mod factory;
pub(crate) mod interface;
/// Input classification operations.
mod service;
#[cfg(test)]
mod service_test;
/// Classification accumulators and prepared attempt records.
pub(crate) mod types;
