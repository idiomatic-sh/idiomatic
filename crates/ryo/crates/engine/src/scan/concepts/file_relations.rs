//! Host tables contract, engine filesystem relations, extent validation, and named relation reads.

pub mod interface;
pub(crate) mod schema;
#[cfg(test)]
mod schema_test;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
#[cfg(test)]
mod types_test;
