//! Witness test pricing contract and caller-selected pricing and compaction policies.

pub(crate) mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
