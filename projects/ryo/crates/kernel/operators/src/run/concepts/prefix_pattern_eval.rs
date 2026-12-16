//! Multi-hop tree-pattern execution over `FileTree` CSR with rarest-kind anchor selection.

pub(crate) mod constants;
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
