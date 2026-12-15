//! Two-pass pack expansion (producers then deferred observers) with rollback.

pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
