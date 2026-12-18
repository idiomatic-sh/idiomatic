//! Pure language preparation, slot execution plan assembly, rule-pack grouping, and shard
//! routing for engine invocations.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
pub(crate) mod service_test;
pub(crate) mod types;
