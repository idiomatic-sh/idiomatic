//! The `walked_values` domain concept: decoding TOML keys and scalar values into row cells.

pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
