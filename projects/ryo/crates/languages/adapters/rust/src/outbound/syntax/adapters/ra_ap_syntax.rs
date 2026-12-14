//! The `ra_ap_syntax` syntax adapter module.

mod adapter;
mod arguments;
mod constants;
pub(crate) mod factory;
#[cfg(test)]
pub(crate) mod fixtures;
mod schemas;
mod types;
mod writer;

#[cfg(test)]
mod adapter_test;
