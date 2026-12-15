//! In-memory `corpus` adapter over caller-supplied files and project inventory.

mod adapter;
pub(super) mod constants;
pub(crate) mod factory;
pub(crate) mod types;

#[cfg(test)]
mod adapter_test;
