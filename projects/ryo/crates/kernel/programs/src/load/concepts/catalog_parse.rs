//! Session catalog parsing, blank-rule skipping, pack grouping, and shape merging.
pub(crate) mod factory;
pub(crate) mod interface;

/// Catalog parsing, grouping, and shape merging operations.
mod service;
#[cfg(test)]
mod service_test;
/// Parsed pack payloads and request-order records.
pub(crate) mod types;
