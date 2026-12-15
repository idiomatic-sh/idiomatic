//! Compile 2-source `Select`, `Edges`, `Antijoin`, and `Axis` steps into multi-register `ChainState`s.

pub mod factory;
pub mod interface;
pub mod schema;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
