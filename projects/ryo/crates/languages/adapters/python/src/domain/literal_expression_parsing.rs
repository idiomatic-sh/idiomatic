//! Lazy syntactic outcomes of original string carriers, without parser-library values.

/// Shared constants for literal expression parsing.
pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;

pub(crate) mod types;

#[cfg(test)]
mod service_test;
