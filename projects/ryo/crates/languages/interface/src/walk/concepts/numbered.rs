//! Numbered walk wrapper, typed worker reader, and language registration contract.

pub mod constants;
pub mod factory;
pub mod interface;
pub mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
pub(crate) mod service_test;
