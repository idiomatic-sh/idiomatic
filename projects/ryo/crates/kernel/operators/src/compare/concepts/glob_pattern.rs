//! Interpret glob patterns that fall outside the compiled ASCII regex subset.
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
