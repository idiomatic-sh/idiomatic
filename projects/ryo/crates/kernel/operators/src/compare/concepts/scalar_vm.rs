//! Worker-bound comparison, spelling and file rejection.
pub mod factory;
pub mod interface;
mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
pub(in crate::compare) mod service_test;
