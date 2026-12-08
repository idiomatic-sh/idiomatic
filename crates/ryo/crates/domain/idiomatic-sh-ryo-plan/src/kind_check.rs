//! Crate-private syntax kind vocabulary check.

pub(crate) mod constants;
/// Internal kind-check interface.
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
