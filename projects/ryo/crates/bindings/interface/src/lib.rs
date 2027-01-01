#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub use instrumentation::Instruments;

/// Host-language binding port, passive request types, schema behavior, and error vocabulary.
pub mod binding;
/// Public crate factory constructing the measured request validation service.
pub mod factory;
/// Deterministic request validation contract, bounds, and measured service.
pub mod validation;
