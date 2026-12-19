//! Two-pass pack expansion (producers then deferred observers) with rollback.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
