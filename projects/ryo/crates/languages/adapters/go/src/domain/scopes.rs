//! The go domain's `scopes` concept: the function that holds an element, which a row names as its owner.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
