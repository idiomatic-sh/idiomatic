//! Pure language preparation, slot execution plan assembly, rule-pack grouping, and shard
//! routing for engine invocations.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
pub(crate) mod service_test;
pub mod types;
