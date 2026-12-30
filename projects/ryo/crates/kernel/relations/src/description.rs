//! Structural grammar vocabularies, syntax codes, capabilities, and property catalogs.

mod constants;
pub mod errors;
#[cfg(test)]
mod errors_test;
pub(crate) mod factory;
pub mod interface;
pub mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
