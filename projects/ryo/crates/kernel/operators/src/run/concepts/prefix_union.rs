//! Runtime prescreening, lazy stop evaluation, and materialization for `MatcherPlan::Union`.

/// Typed inputs and scratch borrowed by the physical operation.
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
