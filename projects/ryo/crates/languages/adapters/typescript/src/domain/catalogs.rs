//! The typescript domain's `catalogs` concept: dependency specs, and workspace catalogs.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;

#[cfg(test)]
mod service_test;
