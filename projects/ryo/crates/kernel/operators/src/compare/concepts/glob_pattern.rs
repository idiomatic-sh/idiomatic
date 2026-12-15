//! Interpret glob patterns that fall outside the compiled ASCII regex subset.
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
