//! The `jsonc_parser` adapter for the JSON `syntax` outbound port.

mod adapter;
mod constants;
pub(crate) mod factory;
mod schemas;
mod types;
mod writer;

#[cfg(test)]
mod adapter_test;
#[cfg(test)]
pub(crate) mod fixtures;
