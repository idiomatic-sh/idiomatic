//! Compile 2-source `Select`, `Edges`, `Antijoin`, and `Axis` steps into multi-register `ChainState`s.

pub mod factory;
pub mod interface;
pub mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
mod service_test;
