//! The conditions port, implemented with `cargo-platform`, the crate Cargo itself reads platforms with.

mod adapter;
pub(crate) mod factory;

#[cfg(test)]
mod adapter_test;
