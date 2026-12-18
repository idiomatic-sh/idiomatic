//! Per-file evaluation driver, project layout population, and cross-file carry flushing.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
mod types;
