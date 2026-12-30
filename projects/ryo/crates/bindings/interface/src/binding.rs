//! Host-language binding port, passive request types, errors, and input validation.

/// Binding error vocabulary.
pub mod errors;
/// Host-language binding service port.
pub mod interface;
/// Passive data types exchanged across `QueryBindingServicePort`.
pub mod types;
/// Deterministic input validation shared by every binding adapter.
pub mod validation;

#[cfg(test)]
mod validation_test;
