//! SQL `SyntaxTreeOutboundPort` adapter backed by Apache `DataFusion`'s `sqlparser`.

mod adapter;
#[cfg(test)]
mod adapter_probe_test;
#[cfg(test)]
mod adapter_round5_test;
#[cfg(test)]
mod adapter_test;
mod constants;
pub(crate) mod factory;
mod passes;
mod schemas;
mod types;
