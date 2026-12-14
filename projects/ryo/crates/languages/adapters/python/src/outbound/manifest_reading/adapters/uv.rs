//! The manifest reading port, implemented for `uv`'s tables in `pyproject.toml`.

mod adapter;
mod constants;
pub(crate) mod factory;
mod schemas;

#[cfg(test)]
mod adapter_test;
