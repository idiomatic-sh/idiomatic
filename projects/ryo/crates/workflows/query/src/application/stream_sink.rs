//! Per-worker streaming hit sink forwarding mid-file chunks to warm-cache spills and the caller sink.

mod constants;
pub(crate) mod errors;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
