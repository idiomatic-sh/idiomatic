//! The python domain's `packages` concept: the packages the manifests of a repository declare, and how they hold and need one another.

pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
