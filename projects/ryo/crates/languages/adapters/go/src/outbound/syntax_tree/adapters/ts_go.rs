//! Zero-copy Go `SyntaxTreeOutboundPort` adapter backed by `tree-sitter-go`.

mod adapter;
#[cfg(test)]
mod adapter_test;
mod constants;
pub(crate) mod factory;
mod passes;
mod schemas;
mod types;
