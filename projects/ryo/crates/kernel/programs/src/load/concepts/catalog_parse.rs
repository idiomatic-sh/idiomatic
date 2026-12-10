//! Session catalog parsing, blank-rule skipping, pack grouping, and shape merging.

/// Catalog parsing, grouping, and shape merging operations.
pub(crate) mod service;
#[cfg(test)]
mod service_test;
/// Parsed pack payloads and request-order records.
pub(crate) mod types;
