#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

/// Construct the query workflow with caller-selected ports.
pub mod factory;
/// Inbound query execution use cases.
pub mod inbound;

#[cfg(test)]
pub(crate) mod cases;
