//! Binds scalar predicates to worker resources and evaluates them against typed cells.
/// Registered scalar function implementations.
pub mod collections;
pub(crate) mod constants;
pub mod factory;
pub mod interface;
/// Cells, spellings and cache lookups shared with scalar evaluators.
pub mod schema;
pub(crate) mod service;
#[cfg(test)]
pub(crate) mod service_test;
pub mod types;

/// scalar comparison sub-concepts.
pub mod concepts;
#[cfg(test)]
mod schema_test;
#[cfg(test)]
mod types_test;
