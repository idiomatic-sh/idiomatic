//! Deduplicated physical column bindings and row projection adapters.
pub(crate) mod interface;
pub(crate) mod schema;
#[cfg(test)]
mod schema_test;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
