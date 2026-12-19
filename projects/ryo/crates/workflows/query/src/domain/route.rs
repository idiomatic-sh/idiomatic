//! File routing: overlay merging, deterministic shard weighting and least-loaded bin packing,
//! and pure `HostTablesServicePort` implementation over request host relations.

pub(crate) mod concepts;
mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
pub(crate) mod service_test;
