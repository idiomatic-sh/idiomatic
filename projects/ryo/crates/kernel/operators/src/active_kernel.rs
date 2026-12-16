//! Bind the worker's recursive driver, file inputs and resources for one dispatch.
pub mod factory;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
