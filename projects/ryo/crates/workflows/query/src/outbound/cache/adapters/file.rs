//! On-disk findings store adapter under `findings.bin` inside the configured cache directory.

mod adapter;
mod constants;
pub(crate) mod factory;
mod schemas;
pub(crate) mod types;
mod writer;

#[cfg(test)]
mod adapter_test;
