//! The syntax port, implemented with `tree_sitter_go`.

pub(crate) mod adapter;
#[cfg(test)]
mod adapter_test;
mod constants;
#[cfg(test)]
pub(crate) mod fixtures;
mod schemas;
pub(crate) mod types;
