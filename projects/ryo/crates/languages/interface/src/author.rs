//! Language author library, shared value types, and domain concepts.

pub mod concepts;
pub mod errors;
#[cfg(test)]
mod errors_test;
pub(crate) mod factory;
mod schema;
#[cfg(test)]
mod schema_test;
pub mod service;
#[cfg(test)]
pub(crate) mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
