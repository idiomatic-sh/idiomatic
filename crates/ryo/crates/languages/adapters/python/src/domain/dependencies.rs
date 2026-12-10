//! The python domain's `dependencies` concept: which requirements of a package are on another package of the repository.

pub(crate) mod interface;
pub(crate) mod service;

#[cfg(test)]
mod service_test;
