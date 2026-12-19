//! Parser diagnostic storage and syntax-error row projection.

pub(crate) mod constants;
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
