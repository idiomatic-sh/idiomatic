//! Worker-local fused single-pass syntax prefix execution, scratch lifecycle, and lazy materialization.

pub(crate) mod constants;
pub(crate) mod factory;
/// Fused syntax pass and its worker binding.
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
