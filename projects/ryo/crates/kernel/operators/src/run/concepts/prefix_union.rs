//! Runtime prescreening, lazy stop evaluation, and materialization for `MatcherPlan::Union`.

pub mod factory;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub mod types;
