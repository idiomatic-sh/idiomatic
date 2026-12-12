//! Borrowed equality and semantic keys for ordered-match partitions.
pub(crate) mod interface;
pub(crate) mod schema;
#[cfg(test)]
mod schema_test;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
