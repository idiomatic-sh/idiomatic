//! The `ra_ap_syntax` syntax adapter module.

pub(crate) mod adapter;
pub(crate) mod arguments;
mod constants;
#[cfg(test)]
pub(crate) mod fixtures;
mod schemas;
pub(crate) mod types;
pub(crate) mod writer;

#[cfg(test)]
mod adapter_test;
