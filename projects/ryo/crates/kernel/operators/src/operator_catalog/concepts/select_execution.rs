//! Bind projected shapes, scan candidate rows, and execute closure-seeded selects.
pub mod factory;
pub mod interface;
pub(crate) mod schema;
mod service;
#[cfg(test)]
mod service_test;
