//! Bind one prepared operation with the worker's selected policies.
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
mod service_test;
