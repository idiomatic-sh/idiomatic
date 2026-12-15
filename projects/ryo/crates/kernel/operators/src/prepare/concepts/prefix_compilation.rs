//! Compile eligible single-node syntax prefix chains from `BoundGraph` into a flat CSR program.

mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
