//! Propagate state transitions from roots over the supplied lattice.
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
