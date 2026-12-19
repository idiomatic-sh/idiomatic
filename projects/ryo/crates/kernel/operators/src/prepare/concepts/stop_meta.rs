//! Precomputation of static `StopFlags`, `StopDeps`, and frame-gate producer metadata.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
