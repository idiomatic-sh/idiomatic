//! Compile eligible single-node syntax prefix chains from `BoundGraph` into a flat CSR program.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
