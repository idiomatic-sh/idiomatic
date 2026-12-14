//! Querying immutable host-observed project entry batches.

pub mod factory;
pub mod interface;
mod service;
pub(crate) use service::CandidateInventory;
#[cfg(test)]
mod service_test;
