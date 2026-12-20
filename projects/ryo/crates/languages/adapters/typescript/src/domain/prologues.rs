//! The typescript domain's `prologues` concept: the directive prologues of a file and of the functions in it.

pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
