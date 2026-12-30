//! Shared language connection vocabulary, source validation service, and errors.

pub mod concepts;
pub mod errors;
#[cfg(test)]
mod errors_test;
pub(crate) mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
