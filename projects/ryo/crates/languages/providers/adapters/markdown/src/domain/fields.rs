//! Structural child field roles for Markdown syntax trees.

pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod types;

mod service;

#[cfg(test)]
mod service_test;
