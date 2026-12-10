//! The `jsonc_parser` adapter for the JSON `syntax` outbound port.

pub(crate) mod adapter;
mod constants;
mod schemas;
pub(crate) mod types;
mod writer;

#[cfg(test)]
mod adapter_test;
#[cfg(test)]
pub(crate) mod fixtures;
