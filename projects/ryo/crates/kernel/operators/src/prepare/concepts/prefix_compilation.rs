//! Compile eligible single-node syntax prefix chains from `BoundGraph` into a flat CSR program.

mod constants;
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
