//! The manifest reading port, implemented for the tables Poetry reads in `pyproject.toml`.

mod adapter;
mod constants;
pub(crate) mod factory;
mod schemas;

#[cfg(test)]
mod adapter_test;
