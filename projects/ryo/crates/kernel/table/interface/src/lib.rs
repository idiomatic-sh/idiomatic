#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

/// Construct the table primitives service with caller-selected instrumentation.
pub mod factory;
/// Primitive counts, byte offsets, spans, positions, and borrowed names.
pub mod table;
