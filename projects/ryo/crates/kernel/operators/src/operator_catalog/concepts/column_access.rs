//! Open and reuse cursors on the reader chosen for the current operation.
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
