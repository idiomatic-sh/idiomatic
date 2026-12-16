//! Bind scalar expressions to source columns and worker words.
pub mod factory;
pub mod interface;
pub mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
pub(crate) mod service_test;
pub(in crate::compare) mod types;
#[cfg(test)]
mod types_test;
