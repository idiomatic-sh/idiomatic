//! Cross-file rule grouping, plan validation, placement caching, host binding, and shard
//! evaluation.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
