//! Allocate prepared table writers, gather keys, and finalize worker tables.
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
