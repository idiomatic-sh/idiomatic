//! Worker-selected graph cursors and adjacency loans.
pub mod factory;
pub mod interface;
#[cfg(test)]
pub(crate) mod interface_test;
mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
