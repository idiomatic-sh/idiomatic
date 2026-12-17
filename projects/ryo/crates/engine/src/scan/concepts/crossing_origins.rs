//! Cross-file crossing projection deduplication, per-file carry batching, and `ProjectTablesServicePort` port.

pub mod factory;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
