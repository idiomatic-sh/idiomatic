//! Zero-copy `SyntaxTreeServicePort` adapter backed by `swc_html_parser`.

mod adapter;
mod constants;
pub(crate) mod factory;
mod passes;
mod schemas;
mod types;

#[cfg(test)]
mod adapter_test;
