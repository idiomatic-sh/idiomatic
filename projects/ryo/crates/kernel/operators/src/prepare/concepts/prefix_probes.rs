//! Existential probe, `Antijoin`, and `Axis` lowering for multi-hop tree patterns.

pub(crate) mod interface;
pub(crate) mod schema;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
