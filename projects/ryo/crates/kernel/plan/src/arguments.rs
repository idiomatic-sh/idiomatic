//! Primitive call-argument consumers for pack expansion.

pub(crate) mod constants;
pub(crate) mod factory;
/// Operations exposed to composition callers.
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;

/// Named values passed to operator decoding.
pub mod types;
