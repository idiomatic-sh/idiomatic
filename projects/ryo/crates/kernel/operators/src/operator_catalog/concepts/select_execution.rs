//! Bind projected shapes, scan candidate rows, and execute closure-seeded selects.
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
