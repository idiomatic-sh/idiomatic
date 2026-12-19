//! Runtime prescreening, lazy stop evaluation, and materialization for `MatcherPlan::Union`.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;

#[cfg(test)]
mod types_test;
