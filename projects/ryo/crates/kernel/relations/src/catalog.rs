//! Admitted relations and their column schemas.

#[macro_use]
pub(crate) mod schema;
pub(crate) mod collections;
pub mod constants;
pub(crate) mod factory;
pub mod interface;
pub(crate) mod service;
pub mod types;

#[cfg(test)]
mod service_test;

#[cfg(test)]
mod types_test;
