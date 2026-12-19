//! Cross-file evaluation: handover transfer, project population joining,
//! last-reader release, repeat memoization, rule budgets, and shard spreading.

pub mod concepts;
pub(crate) mod constants;
pub mod errors;
#[cfg(test)]
mod errors_test;
pub mod factory;
pub mod interface;
pub(crate) mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
pub(crate) mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
