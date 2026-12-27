//! Pure-Rust strictly iterative flat-preorder Elixir syntax-tree adapter.

mod adapter;
mod constants;
pub(crate) mod factory;
mod passes;
mod schemas;
mod types;

#[cfg(test)]
mod adapter_probe_test;
#[cfg(test)]
mod adapter_test;
#[cfg(test)]
mod schemas_test;
