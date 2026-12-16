/// Program preparation and snapshot services.
pub mod concepts;
/// Wire names and static stop-flag masks observed at the prepare boundary.
pub(crate) mod constants;

pub mod factory;
pub mod interface;
pub(crate) mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
pub(crate) mod types_test;
