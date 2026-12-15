//! Two-pass pack expansion (producers then deferred observers) with rollback.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
