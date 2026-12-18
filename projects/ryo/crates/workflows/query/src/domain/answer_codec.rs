//! Pure length-prefixed framing for cached query answer payloads and deterministic SHA-256 scope
//! and file key derivation.

pub mod concepts;
pub mod constants;
pub mod errors;
pub mod factory;
pub mod interface;
mod service;
pub mod types;

#[cfg(test)]
mod service_test;
