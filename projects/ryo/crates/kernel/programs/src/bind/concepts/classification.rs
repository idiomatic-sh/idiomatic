//! File-phase input classification, supply resolution, and tree-need derivation.

/// Input classification operations.
pub(crate) mod service;
#[cfg(test)]
mod service_test;
/// Classification accumulators and prepared attempt records.
pub(crate) mod types;
