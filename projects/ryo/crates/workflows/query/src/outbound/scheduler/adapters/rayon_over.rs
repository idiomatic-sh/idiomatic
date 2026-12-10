//! Caller-supplied Rayon thread-pool adapter for the `scheduler` port.

pub(crate) mod adapter;
pub(crate) mod connection;

#[cfg(test)]
mod adapter_test;
