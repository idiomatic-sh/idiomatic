//! Bind closed-partition eligibility and row gathering to the same worker.
pub mod factory;
pub mod interface;
pub mod schema;
mod service;
#[cfg(test)]
mod service_test;
