//! Pure length-prefixed framing for cached query answer payloads and deterministic SHA-256 scope
//! and file key derivation.

pub(crate) mod concepts;
pub(crate) mod constants;
pub(crate) mod errors;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
