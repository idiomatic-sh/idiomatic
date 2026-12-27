//! Zero-shadow-tree `SyntaxTreeOutboundPort` adapter over `ra_ap_syntax::GreenNode`.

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
