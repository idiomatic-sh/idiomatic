//! Iterative structural grammar parser sub-concept.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub(in crate::pattern) mod types;
