//! Typed `RowWriter` staging, observation batching, precollected slicing, and closed project
//! collection helpers.

pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
