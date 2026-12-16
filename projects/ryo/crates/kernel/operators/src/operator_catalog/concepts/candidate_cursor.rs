//! Bind a candidate source once and advance its row tuples.
pub(super) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
