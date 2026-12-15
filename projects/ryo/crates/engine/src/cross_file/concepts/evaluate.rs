//! Cross-file rule grouping, plan validation, placement caching, host binding, and shard
//! evaluation.

pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
