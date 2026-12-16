//! Execution with file dependencies fixed at construction.
pub mod factory;
pub mod interface;
#[cfg(test)]
pub(crate) mod interface_test;
mod service;
pub(crate) use service::FileRunService;
