//! Publish completed results into their assigned worker frames.
pub mod factory;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
