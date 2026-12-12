//! Keyed antijoin right-side evaluation for single-consumer producers.
pub(crate) mod interface;
pub(crate) mod schema;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
