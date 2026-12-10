//! The python domain's `manifests` concept: one reader for each relation the language reads from the manifests of a project and the
//! links between its files.

pub(crate) mod collections;
pub(crate) mod interface;
pub(crate) mod service;

#[cfg(test)]
mod service_test;
