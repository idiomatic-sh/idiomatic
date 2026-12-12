//! Execute ordered-pair and set-algebra kernels on worker buffers.
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
