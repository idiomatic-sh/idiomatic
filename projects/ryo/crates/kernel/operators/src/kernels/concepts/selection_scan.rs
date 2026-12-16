//! Execute a selection with bound readers, writer, file state, and projection scratch.
pub(crate) mod factory;
pub mod interface;
pub(crate) mod service;
pub mod types;

#[cfg(test)]
mod service_test;
