//! Zero-shadow-tree `SyntaxTreeOutboundPort` adapter over `ra_ap_syntax::GreenNode`.

mod adapter;
#[cfg(test)]
mod adapter_test;
mod constants;
pub(crate) mod factory;
mod schemas;
#[cfg(test)]
mod schemas_test;
mod types;
