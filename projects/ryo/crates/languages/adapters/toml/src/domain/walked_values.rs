//! The `walked_values` domain concept: decoding TOML keys and scalar values into row cells.

pub(crate) mod constants;
pub(crate) mod interface;
pub(crate) mod service;

#[cfg(test)]
mod service_test;
