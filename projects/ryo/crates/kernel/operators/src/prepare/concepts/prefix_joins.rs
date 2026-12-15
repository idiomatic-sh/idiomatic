//! Compile 2-source `Select` joins (inner joins and `ProbeMark::Probed` semijoins) into `ChainState`s.

pub mod factory;
pub mod interface;
pub mod schema;
mod service;
#[cfg(test)]
mod service_test;
