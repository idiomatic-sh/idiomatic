//! Allocate prepared table writers, gather keys, and finalize worker tables.
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
