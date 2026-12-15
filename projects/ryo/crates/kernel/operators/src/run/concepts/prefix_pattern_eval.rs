//! Multi-hop tree-pattern execution over `FileTree` CSR with rarest-kind anchor selection.

pub mod factory;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
