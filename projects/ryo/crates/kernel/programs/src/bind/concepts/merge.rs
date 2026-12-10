//! Step-phase classification, crossing interning, and merged binding assembly.

/// Merge, step-phase, crossing, and entry-publishing operations.
pub(crate) mod service;
#[cfg(test)]
mod service_test;
/// Merge slots, step phases, and engine supply tags.
pub(crate) mod types;
