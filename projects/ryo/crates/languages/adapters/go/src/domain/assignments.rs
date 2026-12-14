//! The go domain's `assignments` concept: the two sides of an assignment, a short variable declaration and a `range` clause.

pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
