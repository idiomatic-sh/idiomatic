//! Lowering, logical merging, and query judgment.

pub mod concepts;
pub(crate) mod constants;
/// Plan and judgment error types.
pub mod errors;
#[cfg(test)]
mod errors_test;
pub mod factory;
/// Public [`crate::lower::interface::LowerServicePort`] trait.
pub mod interface;
pub mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
pub(crate) mod service_test;
/// Public plan request and output types.
pub mod types;
#[cfg(test)]
mod types_test;
