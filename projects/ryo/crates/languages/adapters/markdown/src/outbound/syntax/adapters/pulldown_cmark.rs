//! The `pulldown_cmark` adapter of the `syntax` port.

mod adapter;
mod constants;
pub(crate) mod factory;
mod schemas;
mod types;
mod writer;

#[cfg(test)]
pub(crate) mod fixtures;

#[cfg(test)]
mod adapter_test;
