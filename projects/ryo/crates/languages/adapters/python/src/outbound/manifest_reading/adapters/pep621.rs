//! The manifest reading port, implemented for PEP 621 and PEP 735 in `pyproject.toml`.

mod adapter;
mod constants;
pub(crate) mod factory;
mod schemas;

#[cfg(test)]
mod adapter_test;
