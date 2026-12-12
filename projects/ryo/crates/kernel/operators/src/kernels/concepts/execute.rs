//! Execute standard relational and traversal steps over already-opened readers.
pub(crate) mod interface;
pub(crate) mod schema;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
