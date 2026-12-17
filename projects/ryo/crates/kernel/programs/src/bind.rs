//! Owner-side binding of loaded programs for one language before workers start.

/// Selectable components for input classification and merged program preparation.
pub mod concepts;
/// Wire names for rule binding measurements.
pub(crate) mod constants;
pub mod factory;
/// Use-case contract for binding loaded programs on the owner.
pub mod interface;
/// Binding service, input classification, merge preparation, and `BoundPrograms` readers.
mod service;
#[cfg(test)]
mod service_test;
/// Request, binding, read, crossing, and `BoundPrograms` types.
pub mod types;
#[cfg(test)]
mod types_test;
