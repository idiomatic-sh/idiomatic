#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

/// Host-language binding port, passive request types, schema behavior, and error vocabulary.
pub mod binding;
/// Deterministic request validation contract and recursive parameter bounds.
pub mod validation;
