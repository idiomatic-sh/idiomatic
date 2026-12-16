//! Execute select, lookup, and closure-seeded join kernels on worker buffers.
pub mod factory;
pub mod interface;
pub(crate) mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
