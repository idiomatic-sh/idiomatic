//! Visit matching source ranges using the current file dictionary and row sink.
pub mod factory;
pub mod interface;
#[cfg(test)]
mod interface_test;
pub(crate) mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
