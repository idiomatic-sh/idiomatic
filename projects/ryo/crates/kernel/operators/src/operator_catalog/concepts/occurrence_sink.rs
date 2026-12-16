//! Visit matching source ranges using the current file dictionary and row sink.
pub(crate) mod interface;
#[cfg(test)]
mod interface_test;
pub(crate) mod schema;
#[cfg(test)]
mod schema_test;
pub(crate) mod types;
