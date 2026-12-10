//! On-disk findings store adapter under `findings.bin` inside the configured cache directory.

pub(crate) mod adapter;
mod constants;
mod schemas;
pub(crate) mod types;
mod writer;

#[cfg(test)]
mod adapter_test;
