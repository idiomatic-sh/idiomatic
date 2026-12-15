//! Execute select, lookup, and closure-seeded join kernels on worker buffers.
pub mod factory;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub mod types;
