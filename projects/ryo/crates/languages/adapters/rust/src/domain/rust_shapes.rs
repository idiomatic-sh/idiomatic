//! The `shapes` domain concept: structural equivalence classes over a file's syntax tree.

mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;

#[cfg(test)]
mod service_test;
