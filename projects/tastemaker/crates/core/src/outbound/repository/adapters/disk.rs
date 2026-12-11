//! The repository port, implemented over the disk.

pub(crate) mod adapter;
mod constants;
pub(crate) mod types;
mod writer;

#[cfg(test)]
mod adapter_test;
