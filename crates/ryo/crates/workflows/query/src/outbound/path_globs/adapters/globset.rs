//! Fast literal, prefix, and `globset`-backed adapter for the `path_globs` port.

pub(crate) mod adapter;
pub(super) mod constants;
pub(super) mod types;

#[cfg(test)]
mod adapter_test;
