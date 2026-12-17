//! The `ruff_python_parser` syntax adapter.

mod adapter;
#[cfg(test)]
mod adapter_test;
mod constants;
pub(crate) mod factory;
#[cfg(test)]
pub(crate) mod fixtures;
mod passes;
mod schemas;
#[cfg(test)]
pub(crate) mod schemas_test;
mod types;
