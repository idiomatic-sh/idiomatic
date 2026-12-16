//! Static closed partition-keyed subgraph analysis run once at `prepare` time.
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
