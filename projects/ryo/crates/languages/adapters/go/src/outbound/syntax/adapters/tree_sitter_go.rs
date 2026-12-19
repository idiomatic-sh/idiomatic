//! The syntax port, implemented with `tree_sitter_go`.

mod adapter;
#[cfg(test)]
mod adapter_test;
mod constants;
pub(crate) mod factory;
#[cfg(test)]
pub(crate) mod fixtures;
mod schemas;
mod types;
mod writer;
