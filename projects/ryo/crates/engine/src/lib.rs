#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

/// Stateless zero-copy structural program execution over syntax-tree files.
pub mod execute;
/// Construct the canonical execution engine with caller-selected ports.
pub mod factory;
