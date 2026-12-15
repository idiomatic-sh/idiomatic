//! Precomputation of static `StopFlags`, `StopDeps`, and frame-gate producer metadata.

pub(in crate::prepare) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
