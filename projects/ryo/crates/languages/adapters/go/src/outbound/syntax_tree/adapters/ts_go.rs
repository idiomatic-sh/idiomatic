//! Zero-copy Go `SyntaxTreeOutboundPort` adapter backed by a pure-Rust flat preorder Go 1.24 parser.

mod adapter;
#[cfg(test)]
mod adapter_probe_test;
#[cfg(test)]
mod adapter_test;
mod constants;
pub(crate) mod factory;
mod passes;
mod schemas;
mod types;
