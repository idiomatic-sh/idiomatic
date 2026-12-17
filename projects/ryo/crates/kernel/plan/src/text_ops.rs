//! Typed operator call builders for span, text, render, prefix, and subtree-class operators.

mod constants;
pub mod factory;
/// Operations exposed to composition callers.
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
