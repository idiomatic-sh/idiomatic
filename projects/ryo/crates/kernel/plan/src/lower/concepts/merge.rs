//! Worker logical program merging and node deduplication.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
