//! File-local and cross-file cut analysis.

pub mod concepts;
pub(crate) mod constants;
pub mod factory;
/// Public [`interface::PartitionServicePort`] seam.
pub mod interface;
/// Helpers for cut and key data.
mod service;
#[cfg(test)]
mod service_test;
/// Public cut, crossing, demand, and slice types.
pub mod types;
#[cfg(test)]
mod types_test;
