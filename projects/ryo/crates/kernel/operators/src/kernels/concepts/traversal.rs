//! Execute graph traversal, axis, ordered-dfs, and worklist kernels.
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
