//! Execute ordered-pair and set-algebra kernels on worker buffers.
pub(crate) mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
