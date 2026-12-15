//! Compile 2-source `Select` joins (inner joins and `ProbeMark::Probed` semijoins) into `ChainState`s.

pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod schema;
mod service;
#[cfg(test)]
mod service_test;
