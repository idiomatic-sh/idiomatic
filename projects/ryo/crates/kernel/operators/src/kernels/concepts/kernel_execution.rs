//! A single execution retains exclusive access to the worker up to publication or rollback.
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
