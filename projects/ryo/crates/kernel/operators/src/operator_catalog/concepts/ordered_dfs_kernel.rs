//! Traverse ordered outgoing edges with reusable worker storage.
pub(crate) mod factory;
pub(crate) mod interface;
mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
mod service_test;
