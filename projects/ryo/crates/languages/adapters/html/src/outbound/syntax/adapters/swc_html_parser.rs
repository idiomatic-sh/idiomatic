//! The `swc_html_parser` adapter implementing `SyntaxOutboundPort`.

mod adapter;
#[cfg(test)]
mod adapter_test;
mod constants;
pub(crate) mod factory;
#[cfg(test)]
pub(crate) mod fixtures;
mod schemas;
mod types;
mod writer;
