//! Caller-supplied Rayon thread-pool adapter for the `scheduler` port.

mod adapter;
pub(crate) mod connection;
pub(crate) mod factory;

#[cfg(test)]
mod adapter_test;
