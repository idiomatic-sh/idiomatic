//! Direct `FileTree` CSR walkers for children, siblings, axes, guards, and existential probes.

pub mod factory;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub mod types;
