//! Existential probe, `Antijoin`, and `Axis` lowering for multi-hop tree patterns.

pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod schema;
mod service;
#[cfg(test)]
mod service_test;
