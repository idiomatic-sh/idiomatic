#[macro_use]
pub(crate) mod schema;
/// Operator contracts and private implementations.
pub mod collections;
/// operator vocabulary and execution sub-concepts.
pub mod concepts;
pub(crate) mod constants;
pub mod errors;
#[cfg(test)]
mod errors_test;
pub mod factory;
pub mod interface;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
