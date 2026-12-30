//! Zero-copy CSS `SyntaxTreeOutboundPort` adapter backed by Servo's `cssparser`.

mod adapter;
#[cfg(test)]
mod adapter_test;
mod constants;
pub(crate) mod factory;
mod passes;
mod schemas;
mod types;
