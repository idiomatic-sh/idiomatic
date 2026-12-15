//! How relation rows are produced and indexed.

pub(crate) mod factory;
pub mod interface;
mod service;
mod types;

#[cfg(test)]
mod service_test;
