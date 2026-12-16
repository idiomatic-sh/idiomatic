//! Probe native tree relations directly for keyed joins without full materialization.
pub mod factory;
pub mod interface;
pub mod schema;
mod service;
#[cfg(test)]
mod service_test;
