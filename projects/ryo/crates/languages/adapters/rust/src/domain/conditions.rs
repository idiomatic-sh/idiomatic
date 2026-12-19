//! The rust domain's `conditions` concept: the platform a dependency is for, as Cargo shows it.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
