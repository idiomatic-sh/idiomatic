//! The `pulldown_cmark` adapter of the `syntax` port.

pub(crate) mod adapter;
mod constants;
mod schemas;
pub(crate) mod types;
mod writer;

#[cfg(test)]
pub(crate) mod fixtures;

#[cfg(test)]
mod adapter_test;
