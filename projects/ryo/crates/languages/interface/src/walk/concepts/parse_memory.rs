//! Uniform syntax-only parse-memory multiplier contract shared by every language adapter.

pub mod constants;
pub mod errors;
#[cfg(test)]
mod errors_test;
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
