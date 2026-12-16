//! Traverse ordered outgoing edges with reusable worker storage.
pub(crate) mod factory;
pub(crate) mod interface;
mod schema;
mod service;
#[cfg(test)]
mod service_test;
