//! Cross-file crossing projection deduplication, per-file carry batching, and `ProjectTables` port.

pub mod interface;
pub mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
