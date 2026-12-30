//! SQL `SyntaxTreeOutboundPort` adapter backed by Apache `DataFusion`'s `sqlparser`.

#[macro_use]
mod schemas;
mod adapter;
#[cfg(test)]
mod adapter_test;
mod constants;
pub(crate) mod factory;
mod passes;
mod types;
