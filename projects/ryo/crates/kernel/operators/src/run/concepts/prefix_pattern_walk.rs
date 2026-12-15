//! Direct `FileTree` CSR walkers for children, siblings, axes, guards, and existential probes.

pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
