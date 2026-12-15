//! Deduplicated pool encoding/decoding and [`crate::PreparedStep`] snapshot conversion.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
