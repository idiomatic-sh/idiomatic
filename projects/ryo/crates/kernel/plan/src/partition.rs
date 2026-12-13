//! File-local and cross-file cut analysis.

pub(crate) mod concepts;
pub(crate) mod constants;
/// Public [`interface::PartitionServicePort`] seam.
pub mod interface;
/// Concrete [`service::PartitionService`] and key/cut helpers.
pub mod service;
#[cfg(test)]
mod service_test;
/// Public cut, crossing, demand, and slice types.
pub mod types;
#[cfg(test)]
mod types_test;
