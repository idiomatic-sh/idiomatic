//! The `declarations` part of the model: the `global` and `nonlocal` names of each scope, where they route a binding, and the
//! deletions that leave a name's origin unproven.

pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
