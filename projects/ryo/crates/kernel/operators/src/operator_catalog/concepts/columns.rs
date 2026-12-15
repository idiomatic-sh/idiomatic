//! Resolve authored column names and output schemas for catalog items.
pub(crate) mod factory;
pub(crate) mod interface;
#[cfg(test)]
mod interface_test;
pub(crate) mod schema;
#[cfg(test)]
mod schema_test;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
