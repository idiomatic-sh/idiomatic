#[macro_use]
pub(crate) mod schema;
/// Private collection of the supported operator items.
pub(crate) mod collections;
/// Internal operator vocabulary and execution sub-concepts.
pub(crate) mod concepts;
pub(crate) mod constants;
pub(crate) mod errors;
#[cfg(test)]
mod errors_test;
pub mod interface;
pub mod service;
#[cfg(test)]
mod service_test;
pub mod types;
#[cfg(test)]
mod types_test;
