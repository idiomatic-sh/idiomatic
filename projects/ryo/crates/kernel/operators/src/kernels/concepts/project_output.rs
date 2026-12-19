//! Select the worker's projection deduplication writer.
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
