//! Scheduler-backed cross-file shard dispatch for the query workflow.

mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
