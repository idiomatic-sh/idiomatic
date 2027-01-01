//! Starlark-Rust VM adapter implementing `VmOutboundPort`.

mod adapter;
#[cfg(test)]
mod adapter_test;
mod connection;
mod constants;
pub(crate) mod factory;
mod types;
