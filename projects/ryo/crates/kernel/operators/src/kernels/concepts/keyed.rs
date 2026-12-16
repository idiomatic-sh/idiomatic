//! Keyed antijoin right-side evaluation for single-consumer producers.
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod schema;
mod service;
#[cfg(test)]
mod service_test;
