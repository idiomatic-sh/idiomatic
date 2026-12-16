//! Allocate prepared table writers, gather keys, and finalize worker tables.
pub(crate) mod interface;
pub(super) mod schema;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
