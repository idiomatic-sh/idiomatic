//! Deduplicated pool encoding/decoding and [`crate::PreparedStep`] snapshot conversion.

pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
