//! Batch execution service coordinating single-file, streaming, and 2-stage multi-file runs.

pub(crate) mod constants;
pub(crate) mod errors;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
