//! Preparation contract shared by planning and kernel execution.
pub(crate) mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
