//! The `toml_parser` adapter of the `syntax` port.

mod adapter;
mod constants;
pub(crate) mod factory;
mod schemas;
mod types;
mod walk;
mod writer;

#[cfg(test)]
mod adapter_test;
#[cfg(test)]
pub(crate) mod fixtures;
