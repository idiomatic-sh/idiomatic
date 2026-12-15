//! Admitted relations and their column schemas.

#[macro_use]
pub mod schema;
pub(crate) mod collections;
mod constants;
pub(crate) mod factory;
pub mod interface;
mod service;
pub mod types;

#[cfg(test)]
pub(crate) mod service_test;

#[cfg(test)]
mod types_test;
