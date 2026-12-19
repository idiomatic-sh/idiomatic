//! Cross-file crossing projection deduplication, per-file carry batching, and crossing filtering.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
