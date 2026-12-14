//! Typed dispatch for the relation readers bound to one worker.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;

#[cfg(test)]
mod service_test;
