//! Disk-backed `corpus` adapter implemented over the `ignore` walker.

pub(crate) mod adapter;
pub(super) mod constants;
pub(crate) mod types;

#[cfg(test)]
mod adapter_test;
