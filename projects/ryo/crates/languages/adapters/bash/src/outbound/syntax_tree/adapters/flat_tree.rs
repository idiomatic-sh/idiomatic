//! Pure-Rust flat-preorder Bash syntax-tree adapter.

mod adapter;
#[cfg(test)]
mod adapter_probe_test;
#[cfg(test)]
mod adapter_test;
mod constants;
pub(crate) mod factory;
#[cfg(test)]
mod parser_audit_test;
mod passes;
mod schemas;
mod types;
