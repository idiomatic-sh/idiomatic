//! Cross-file evaluation: handover transfer, project population joining,
//! last-reader release, repeat memoization, rule budgets, and shard spreading.

pub mod concepts;
pub mod constants;
pub mod errors;
#[cfg(test)]
mod errors_test;
pub(crate) mod factory;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
