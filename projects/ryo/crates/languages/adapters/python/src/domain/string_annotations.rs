//! The python domain's `string_annotations` concept: which string literals of a walked file the language reads as type
//! expressions, decided from where each stands and what the names above it resolve to.

pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
