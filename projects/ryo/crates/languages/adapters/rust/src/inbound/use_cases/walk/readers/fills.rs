//! Typed dispatch for the relation readers selected by the worker.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;

#[cfg(test)]
mod service_test;
