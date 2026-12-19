//! The typescript domain's `links` concept: cross-file import resolution over TypeScript manifests.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
