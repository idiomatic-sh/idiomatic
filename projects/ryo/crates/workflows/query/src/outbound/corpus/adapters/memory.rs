//! In-memory `corpus` adapter over caller-supplied files and project inventory.

mod adapter;
mod constants;
pub(crate) mod factory;
mod types;

#[cfg(test)]
mod adapter_test;
