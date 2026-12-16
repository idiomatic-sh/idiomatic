//! Sorted-band join/semi-join and two-source filter pushdown planning.
pub mod factory;
pub mod interface;
pub mod schema;
mod service;
#[cfg(test)]
mod service_test;
