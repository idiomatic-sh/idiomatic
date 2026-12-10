//! Read a finished syntax tree and lazily build its indexes.

pub mod constants;
pub mod interface;
pub(crate) mod schema;
pub mod service;
pub mod types;

#[cfg(test)]
mod service_test;

#[cfg(test)]
mod types_test;

#[cfg(test)]
mod schema_test;
