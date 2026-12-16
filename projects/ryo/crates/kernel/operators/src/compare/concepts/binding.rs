//! Bind scalar expressions to source columns and worker words.
pub mod factory;
pub mod interface;
pub mod schema;
mod service;
#[cfg(test)]
pub(crate) mod service_test;
