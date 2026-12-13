//! The `swc_html_parser` adapter implementing `SyntaxOutboundPort`.

pub(crate) mod adapter;
#[cfg(test)]
mod adapter_test;
mod constants;
#[cfg(test)]
pub(crate) mod fixtures;
mod schemas;
pub(crate) mod types;
pub(crate) mod writer;
