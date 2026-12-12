//! Worker-local fused single-pass syntax prefix execution, scratch lifecycle, and lazy materialization.

pub(crate) mod constants;
pub(crate) mod interface;
pub mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
