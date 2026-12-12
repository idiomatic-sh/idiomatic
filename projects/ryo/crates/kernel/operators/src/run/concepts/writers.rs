//! Allocate prepared table writers, gather keys, and finalize worker tables.
pub(crate) mod interface;
pub(crate) mod schema;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
