//! The `numeric_literals` domain concept: decoding numeric literal tokens and reading stored values.

pub(crate) mod constants;
pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
