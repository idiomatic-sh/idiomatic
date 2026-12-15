//! Fast literal, prefix, and `globset`-backed adapter for the `path_globs` port.

mod adapter;
pub(super) mod constants;
pub(crate) mod factory;
pub(crate) mod types;

#[cfg(test)]
mod adapter_test;
