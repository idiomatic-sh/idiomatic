//! Structured call-argument parsers for domain operator arguments.

mod constants;
pub mod factory;
/// Operations exposed to composition callers.
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
/// Plain data types for structured operator argument parsers.
pub mod types;
