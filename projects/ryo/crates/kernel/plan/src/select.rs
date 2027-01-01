//! Fluent selector arena lowering concept translating flat arenas into canonical single-file and multi-file plans.

/// Internal lowering sub-concept.
pub mod concepts;
mod constants;
/// Typed lowering errors for fluent selector arenas.
pub mod errors;
/// Construct the profiled `SelectServicePort` facade.
pub mod factory;
/// Public service contract lowering fluent selector arenas into canonical plans.
pub mod interface;
mod schema;
mod service;
/// Passive arena and query composition data types shared between `ryo-plan` and `ryo-sdk`.
pub mod types;

#[cfg(test)]
mod schema_test;
#[cfg(test)]
mod service_test;
