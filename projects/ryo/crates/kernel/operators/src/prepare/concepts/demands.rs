//! Collect physical provider demands from each rule's reachable inputs.
pub(in crate::prepare) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
