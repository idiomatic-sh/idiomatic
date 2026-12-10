//! The manifest reading port, implemented for the tables Poetry reads in `pyproject.toml`.

pub(crate) mod adapter;
mod constants;
pub(crate) mod schemas;

#[cfg(test)]
mod adapter_test;
