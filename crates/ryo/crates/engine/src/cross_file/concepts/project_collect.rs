//! Typed `RowWriter` staging, observation batching, precollected slicing, and closed project
//! collection helpers.

pub mod schema;
#[cfg(test)]
mod schema_test;
pub mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
