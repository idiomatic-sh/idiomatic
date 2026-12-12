//! Precomputation of static `StopFlags`, `StopDeps`, and frame-gate producer metadata.

pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
