//! Structured call-argument parsers for domain operator arguments.

mod constants;
pub(crate) mod factory;
/// Operations exposed to composition callers.
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
