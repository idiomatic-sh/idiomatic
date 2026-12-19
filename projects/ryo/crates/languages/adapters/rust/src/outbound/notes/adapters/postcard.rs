//! The notes port, implemented with `postcard`.

mod adapter;
mod constants;
pub(crate) mod factory;
mod schemas;
mod types;

#[cfg(test)]
mod adapter_test;
