//! Caller-supplied Rayon thread-pool adapter for the `scheduler` port.

mod adapter;
mod connection;
pub(crate) mod factory;

#[cfg(test)]
mod adapter_test;
