//! Disk-backed `corpus` adapter implemented over the `ignore` walker.

mod adapter;
pub(super) mod constants;
pub(crate) mod factory;
pub(crate) mod types;

#[cfg(test)]
mod adapter_test;
