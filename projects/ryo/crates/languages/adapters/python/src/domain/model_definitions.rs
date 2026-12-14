//! The `definitions` part of the model: every definition of a file with the namespace that owns it, indexed by namespace and
//! name.

pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
