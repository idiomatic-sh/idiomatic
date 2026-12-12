//! Load compatible rule groups into immutable prepared programs.

/// Private sub-concepts for catalog parsing, rule admission, and program assembly.
pub(crate) mod concepts;
/// Wire names, seed spellings, and refusal constants for rule loading.
mod constants;
mod errors;
/// Use-case contract for loading a compatible rule group.
pub mod interface;
/// Loading service, admission and coverage derivation, and `Programs` readers.
pub mod service;
#[cfg(test)]
mod service_test;
/// Request, answer, admission, coverage, refusal, and `Programs` types.
pub mod types;
#[cfg(test)]
mod types_test;
