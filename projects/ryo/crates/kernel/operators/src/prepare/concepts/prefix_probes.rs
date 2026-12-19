//! Existential probe, `Antijoin`, and `Axis` lowering for multi-hop tree patterns.

pub mod factory;
pub mod interface;
pub mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
mod service_test;
