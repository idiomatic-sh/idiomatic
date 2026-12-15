//! Sorted-band join/semi-join and two-source filter pushdown planning.
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod schema;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
