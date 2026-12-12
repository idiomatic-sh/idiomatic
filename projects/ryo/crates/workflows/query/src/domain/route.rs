//! File routing: overlay merging, deterministic shard weighting and least-loaded bin packing,
//! and pure `HostTables` implementation over request host relations.

pub mod concepts;
mod constants;
pub mod service;
pub mod types;

#[cfg(test)]
pub(crate) mod service_test;
