//! Track worklist frontiers and emit reached transitions.
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod schema;
mod service;
#[cfg(test)]
mod service_test;
