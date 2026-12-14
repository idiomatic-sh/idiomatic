//! The rust domain's `refinements` concept.

pub(crate) mod collections;
pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
