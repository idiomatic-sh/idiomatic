//! Probe native tree relations directly for keyed joins without full materialization.
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod schema;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
