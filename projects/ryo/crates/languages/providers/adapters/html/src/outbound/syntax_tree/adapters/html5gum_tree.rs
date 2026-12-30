//! Flat-arena `SyntaxTreeServicePort` adapter backed by `html5gum`.

mod adapter;
mod constants;
pub(crate) mod factory;
mod passes;
mod schemas;
mod types;

#[cfg(test)]
mod adapter_test;
