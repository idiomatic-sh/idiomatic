//! Outbound syntax-tree contract, pure-Rust flat-preorder Elixir adapter, and shared contract fixtures.

pub(crate) mod adapters;
pub(crate) mod interface;
pub(crate) mod types;

#[cfg(test)]
pub(crate) mod fixtures;
