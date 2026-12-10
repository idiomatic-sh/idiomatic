//! Structural key interning with retained per-file storage and collision chains.

pub mod interface;
pub mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
