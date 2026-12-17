//! Capture a read-only catalog once for a scan.
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
pub(crate) mod service_test;
pub(crate) mod types;
