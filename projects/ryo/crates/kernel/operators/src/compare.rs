//! Binds scalar predicates to worker resources and evaluates them against typed cells.
/// Registered scalar function implementations.
pub(crate) mod collections;
pub(crate) mod constants;
pub mod interface;
pub(crate) mod schema;
pub mod service;
#[cfg(test)]
mod service_test;
pub mod types;

/// Internal scalar comparison sub-concepts.
pub(crate) mod concepts;
#[cfg(test)]
mod schema_test;
#[cfg(test)]
mod types_test;
