//! Execute bounded set operations on worker-local tables.
pub mod factory;
pub mod interface;
mod service;

#[cfg(test)]
pub(crate) mod service_test;
mod types;
