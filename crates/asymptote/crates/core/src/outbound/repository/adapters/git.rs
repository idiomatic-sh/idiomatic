//! The repository port, implemented with the git command line.

pub(crate) mod adapter;
pub(crate) mod connection;
mod constants;
mod schemas;
pub(crate) mod settings;

#[cfg(test)]
mod adapter_test;
