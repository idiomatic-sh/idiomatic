//! Sorted-band join/semi-join and two-source filter pushdown planning.
pub(crate) mod factory;
pub mod interface;
pub mod schema;
mod service;
#[cfg(test)]
mod service_test;
