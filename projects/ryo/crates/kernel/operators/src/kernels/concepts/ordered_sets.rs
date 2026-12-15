//! Execute ordered-pair and set-algebra kernels on worker buffers.
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
