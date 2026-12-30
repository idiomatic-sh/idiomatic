//! Region-local flow-graph reachability for `MatchValue::Path` conditions.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
mod types;
