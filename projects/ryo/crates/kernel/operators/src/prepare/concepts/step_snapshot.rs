//! Deduplicated pool encoding/decoding and [`crate::kernel_prepare::types::PreparedStep`] snapshot conversion.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
