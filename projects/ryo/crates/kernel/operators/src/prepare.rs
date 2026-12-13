/// Internal program preparation sub-concepts.
pub(crate) mod concepts;
/// Wire names and static stop-flag masks observed at the prepare boundary.
pub(crate) mod constants;

pub mod interface;
pub(crate) mod schema;
#[cfg(test)]
mod schema_test;
pub mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
