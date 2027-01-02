//! Host-language binding port, passive request types, schema behavior, and error vocabulary.

/// Closed error vocabulary returned by host-language binding loaders.
pub mod errors;
/// Host-language query binding service port.
pub mod interface;
/// Formatting, conversions, and stack-safe lifecycle implementations for binding types.
pub mod schema;
/// Passive request, script, parameter, and output types.
pub mod types;

#[cfg(test)]
mod errors_test;
#[cfg(test)]
mod interface_test;
#[cfg(test)]
mod schema_test;
