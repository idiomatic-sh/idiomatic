//! Bind scalar expressions to source columns and worker words.
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod schema;
mod service;
#[cfg(test)]
pub(crate) mod service_test;
