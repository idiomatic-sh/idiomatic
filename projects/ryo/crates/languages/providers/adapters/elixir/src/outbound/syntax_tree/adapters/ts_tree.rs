//! Pure-Rust strictly iterative flat-preorder Elixir syntax-tree adapter.

mod adapter;
#[cfg(test)]
mod adapter_test;
mod constants;
pub(crate) mod factory;
mod passes;
mod schemas;
mod types;
