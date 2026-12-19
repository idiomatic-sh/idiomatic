//! Load compatible rule groups into immutable prepared programs.
pub mod factory;

/// Selectable components for catalog parsing, rule admission, and program assembly.
pub mod concepts;
/// Wire names, seed spellings, and refusal constants for rule loading.
mod constants;
pub mod errors;
/// Use-case contract for loading a compatible rule group.
pub mod interface;
/// Loading service, admission and coverage derivation, and `Programs` readers.
mod service;
#[cfg(test)]
pub(crate) mod service_test;
/// Request, answer, admission, coverage, refusal, and `Programs` types.
pub mod types;
#[cfg(test)]
mod types_test;
