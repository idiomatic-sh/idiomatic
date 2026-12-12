//! Compile eligible single-node syntax prefix chains from `BoundGraph` into a flat CSR program.

pub(crate) mod constants;
pub(crate) mod interface;
pub(crate) mod schema;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
