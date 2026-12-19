//! Pure package ancestry and module naming, separate from filesystem observations.
pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
