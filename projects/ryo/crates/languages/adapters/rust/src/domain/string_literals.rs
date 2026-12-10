//! The `string_literals` domain concept: identifying readable string tokens in Rust syntax.

pub(crate) mod interface;
pub(crate) mod service;

#[cfg(test)]
mod service_test;
