//! Language author library, shared value types, and domain concepts.

pub mod concepts;
pub mod errors;
#[cfg(test)]
mod errors_test;

pub mod schema;
#[cfg(test)]
mod schema_test;

pub mod types;
#[cfg(test)]
pub(crate) mod types_test;

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
pub(crate) mod service_test;
