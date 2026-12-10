//! The `ra_ap_syntax` syntax adapter module.

pub(crate) mod adapter;
mod arguments;
mod constants;
#[cfg(test)]
pub(crate) mod fixtures;
mod schemas;
pub(crate) mod types;
mod writer;

#[cfg(test)]
mod adapter_test;
