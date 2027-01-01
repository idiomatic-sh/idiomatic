//! Host-language binding port, passive request types, schema behavior, and error vocabulary.

/// Binding error vocabulary.
pub mod errors;
/// Host-language binding service port.
pub mod interface;
/// Non-trivial trait behavior for binding value types.
pub mod schema;
/// Passive data types exchanged across `BindingServicePort`.
pub mod types;

#[cfg(test)]
mod schema_test;
