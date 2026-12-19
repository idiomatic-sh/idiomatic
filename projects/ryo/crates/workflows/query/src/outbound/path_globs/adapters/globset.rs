//! Fast literal, prefix, and `globset`-backed adapter for the `path_globs` port.

mod adapter;
mod constants;
pub(crate) mod factory;
mod types;

#[cfg(test)]
mod adapter_test;
