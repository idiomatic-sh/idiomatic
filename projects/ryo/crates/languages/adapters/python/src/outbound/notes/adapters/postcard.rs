//! The notes port, implemented with `postcard`.

mod adapter;
pub(crate) mod factory;
mod schemas;
mod types;

#[cfg(test)]
mod adapter_test;
