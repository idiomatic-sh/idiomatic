//! Zero-copy `SyntaxTreeServicePort` adapter backed by `ryo_parser_yaml`.

mod adapter;
mod constants;
pub(crate) mod factory;
mod passes;
mod schemas;
mod types;

#[cfg(test)]
mod adapter_test;
