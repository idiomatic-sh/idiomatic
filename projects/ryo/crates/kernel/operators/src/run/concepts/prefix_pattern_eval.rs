//! Multi-hop tree-pattern execution over `FileTree` CSR with rarest-kind anchor selection.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
pub(super) mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
