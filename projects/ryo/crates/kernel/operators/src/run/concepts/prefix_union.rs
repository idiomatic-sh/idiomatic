//! Runtime prescreening, lazy stop evaluation, and materialization for `MatcherPlan::Union`.

pub(crate) mod service;
#[cfg(test)]
mod service_test;
