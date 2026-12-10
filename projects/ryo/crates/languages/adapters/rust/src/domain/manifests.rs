//! The rust domain's `manifests` concept: the relations the manifests of a project give, one item each.

pub(crate) mod collections;
pub(crate) mod interface;
pub(crate) mod service;

#[cfg(test)]
mod service_test;
