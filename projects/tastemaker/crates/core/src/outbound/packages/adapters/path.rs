//! The packages port, implemented over local directories.

pub(crate) mod adapter;
mod constants;
pub(crate) mod types;
mod writer;

#[cfg(test)]
mod adapter_test;
