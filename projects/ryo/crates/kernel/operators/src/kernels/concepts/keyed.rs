//! Keyed antijoin right-side evaluation for single-consumer producers.
pub mod factory;
pub mod interface;
pub mod schema;
mod service;
#[cfg(test)]
mod service_test;
