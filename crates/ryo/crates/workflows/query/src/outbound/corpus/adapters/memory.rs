//! In-memory `corpus` adapter over caller-supplied files and project inventory.

pub(crate) mod adapter;
pub(super) mod constants;
pub(super) mod types;

#[cfg(test)]
mod adapter_test;
