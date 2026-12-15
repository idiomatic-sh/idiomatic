//! Static closed partition-keyed subgraph analysis run once at `prepare` time.
pub mod factory;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
