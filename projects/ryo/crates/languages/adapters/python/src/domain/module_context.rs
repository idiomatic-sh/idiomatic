//! Pure package ancestry and module naming, separate from filesystem observations.
pub(crate) mod constants;
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
