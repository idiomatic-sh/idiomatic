//! Uniform syntax-only parse-memory multiplier contract shared by every language adapter.

pub(crate) mod constants;
pub(crate) mod errors;
#[cfg(test)]
mod errors_test;
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
#[cfg(test)]
mod types_test;
