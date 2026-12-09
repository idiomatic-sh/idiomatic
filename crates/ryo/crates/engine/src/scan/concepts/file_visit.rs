//! Shared call preparation (`FrozenScan`), worker scratch, and demand resolution.

pub(crate) mod schema;
#[cfg(test)]
mod schema_test;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
