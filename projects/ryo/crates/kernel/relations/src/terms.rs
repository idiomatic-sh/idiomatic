//! Declared words, unknowns and their stable symbols.

#[macro_use]
mod schema;
pub(crate) mod collections;
mod constants;
pub(crate) mod factory;
pub mod interface;
mod service;
pub mod types;

#[cfg(test)]
mod service_test;

#[cfg(test)]
mod types_test;
