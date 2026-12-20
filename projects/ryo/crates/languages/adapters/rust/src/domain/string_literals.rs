//! The `string_literals` domain concept: identifying readable string tokens in Rust syntax.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
