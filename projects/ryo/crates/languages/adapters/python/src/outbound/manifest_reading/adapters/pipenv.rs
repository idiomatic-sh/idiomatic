//! The manifest reading port, implemented for the `Pipfile`.

mod adapter;
mod constants;
pub(crate) mod factory;
mod schemas;

#[cfg(test)]
mod adapter_test;
