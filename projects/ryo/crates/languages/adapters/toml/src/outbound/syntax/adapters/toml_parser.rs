//! The `toml_parser` adapter of the `syntax` port.

pub(crate) mod adapter;
mod constants;
mod schemas;
pub(crate) mod types;
pub(crate) mod walk;
pub(crate) mod writer;

#[cfg(test)]
mod adapter_test;
#[cfg(test)]
pub(crate) mod fixtures;
