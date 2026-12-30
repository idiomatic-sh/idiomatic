//! Pure-Rust flat-preorder Bash syntax-tree adapter.

mod adapter;
#[cfg(test)]
mod adapter_test;
mod constants;
pub(crate) mod factory;
mod passes;
mod schemas;
mod types;
