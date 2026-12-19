//! Coverage and typed relation readers shared by the worker.

pub(crate) mod factory;
#[macro_use]
pub(crate) mod interface;
mod service;

#[cfg(test)]
mod service_test;
