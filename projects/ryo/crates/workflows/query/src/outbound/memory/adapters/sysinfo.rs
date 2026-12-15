//! Host-backed `sysinfo` adapter for the `memory` port.

mod adapter;
mod constants;
pub(crate) mod factory;

#[cfg(test)]
mod adapter_test;
