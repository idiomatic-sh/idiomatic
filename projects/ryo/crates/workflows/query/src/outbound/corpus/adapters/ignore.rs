//! Disk-backed `corpus` adapter implemented over the `ignore` walker.

mod adapter;
mod constants;
pub(crate) mod factory;
mod types;

#[cfg(test)]
mod adapter_test;
