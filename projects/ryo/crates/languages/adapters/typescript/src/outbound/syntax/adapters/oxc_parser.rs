//! The syntax port, implemented with `oxc_parser`.

mod adapter;
mod constants;
pub(crate) mod factory;
#[cfg(test)]
pub(crate) mod fixtures;
mod passes;
mod schemas;
mod types;

#[cfg(test)]
mod adapter_test;
