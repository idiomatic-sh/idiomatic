//! Zero-shadow-tree `SyntaxTreeOutboundPort` adapter over `ruff_python_parser`.

mod adapter;
#[cfg(test)]
mod adapter_test;
mod constants;
pub(crate) mod factory;
mod passes;
mod schemas;
#[cfg(test)]
mod schemas_test;
mod types;
