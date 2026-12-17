//! The `frames` part of the model: the sparse environments the flow is interpreted over.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
