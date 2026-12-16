//! Execute bounded set operations on worker-local tables.
pub(crate) mod factory;
pub(crate) mod interface;
mod service;

#[cfg(test)]
mod service_test;
