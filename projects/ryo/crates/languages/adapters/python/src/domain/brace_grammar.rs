//! Decode Python brace format strings and retain field order and diagnostics.

mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
mod types;

#[cfg(test)]
mod service_test;
