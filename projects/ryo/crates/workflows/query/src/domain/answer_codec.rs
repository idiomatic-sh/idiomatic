//! Pure length-prefixed framing for cached query answer payloads and deterministic BLAKE3 scope
//! and file key derivation.

pub mod concepts;
pub mod constants;
pub mod errors;
pub mod service;
pub mod types;

#[cfg(test)]
mod service_test;
