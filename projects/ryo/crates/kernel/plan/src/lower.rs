//! Lowering, logical merging, and query judgment.

pub(crate) mod concepts;
pub(crate) mod constants;
/// Plan and judgment error types.
pub mod errors;
#[cfg(test)]
mod errors_test;
/// Public [`crate::Lower`] trait.
pub mod interface;
/// Concrete [`crate::LowerService`] and `StepNodes` helpers.
mod schema;
#[cfg(test)]
mod schema_test;
pub mod service;
#[cfg(test)]
mod service_test;
/// Public plan request and output types.
pub mod types;
#[cfg(test)]
mod types_test;
