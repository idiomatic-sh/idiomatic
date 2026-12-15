//! Deduplicated pool encoding/decoding and [`crate::kernels::types::PreparedStep`] snapshot conversion.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
