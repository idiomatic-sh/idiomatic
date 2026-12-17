//! Step-phase classification, crossing interning, and merged binding assembly.

mod constants;
pub mod factory;
pub mod interface;
/// Merge, step-phase, crossing, and entry-publishing operations.
mod service;
#[cfg(test)]
mod service_test;
/// Merge slots, step phases, and engine supply tags.
pub mod types;
#[cfg(test)]
mod types_test;
