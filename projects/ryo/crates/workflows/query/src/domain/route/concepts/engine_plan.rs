//! Pure language preparation, slot execution plan assembly, rule-pack grouping, and shard
//! routing for engine invocations.

pub mod service;
#[cfg(test)]
pub(crate) mod service_test;
pub mod types;
