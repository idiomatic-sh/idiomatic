//! Packed disk warm-cache adapter exposing only its crate-visible factory.

mod adapter;
#[cfg(test)]
mod adapter_test;
mod connection;
mod constants;
pub(crate) mod factory;
mod schemas;
mod settings;
mod types;
mod writer;
