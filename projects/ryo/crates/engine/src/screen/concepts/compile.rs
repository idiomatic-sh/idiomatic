//! Witness algebra compilation, arrangement, compaction, and path extraction.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;

pub(crate) mod constants;
