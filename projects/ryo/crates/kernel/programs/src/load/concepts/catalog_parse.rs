//! Session catalog parsing, blank-rule skipping, pack grouping, and shape merging.
pub mod factory;
pub mod interface;

/// Catalog parsing, grouping, and shape merging operations.
mod service;
#[cfg(test)]
mod service_test;
/// Parsed pack payloads and request-order records.
pub mod types;
