//! Interpret glob patterns that fall outside the compiled ASCII regex subset.
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
