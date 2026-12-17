//! Dispatch a request to a keyed provider.
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
pub(crate) mod service_test;
