//! Stateless zero-copy structural program execution over `DirectMatchServicePort`.

pub(crate) mod constants;
pub(crate) mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
