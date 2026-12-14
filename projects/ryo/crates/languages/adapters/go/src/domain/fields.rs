//! Read the names and type of a Go field, excluding an optional struct tag.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;

#[cfg(test)]
mod service_test;
