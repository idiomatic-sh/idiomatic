//! How relation rows are produced and indexed.

pub(crate) mod factory;
pub mod interface;
pub mod schema;
mod service;
mod types;

#[cfg(test)]
mod service_test;
