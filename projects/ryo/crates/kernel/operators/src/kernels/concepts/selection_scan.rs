//! Execute a selection with bound readers, writer, file state, and projection scratch.
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
