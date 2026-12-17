//! Per-file evaluation driver, project layout population, and cross-file carry flushing.

pub mod factory;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
