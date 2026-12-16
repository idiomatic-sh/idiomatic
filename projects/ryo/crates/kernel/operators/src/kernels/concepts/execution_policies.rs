//! Collaborators selected for the lifetime of a kernel worker.
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
pub(crate) mod service_test;
