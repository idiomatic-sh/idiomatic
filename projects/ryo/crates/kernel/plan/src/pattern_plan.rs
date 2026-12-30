//! Vocabulary-bound structural plans.
pub mod concepts;
pub(crate) mod constants;
pub(crate) mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
