//! The notes port, implemented with `postcard`.

mod adapter;
pub(crate) mod factory;
pub(crate) mod schemas;
pub(crate) mod types;

#[cfg(test)]
mod adapter_test;
