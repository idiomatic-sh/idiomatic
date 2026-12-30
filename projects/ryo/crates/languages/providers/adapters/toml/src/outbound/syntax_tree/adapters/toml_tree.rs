//! Canonical `SyntaxTreeServicePort` adapter backed by `toml_parser`.

mod adapter;
#[cfg(test)]
mod adapter_test;
mod constants;
pub(crate) mod factory;
mod passes;
mod schemas;
mod types;
