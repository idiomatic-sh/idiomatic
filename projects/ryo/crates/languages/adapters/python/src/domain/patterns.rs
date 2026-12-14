//! The python domain's `patterns` concept: whether a directory is one a workspace's member or exclude glob names.

pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
