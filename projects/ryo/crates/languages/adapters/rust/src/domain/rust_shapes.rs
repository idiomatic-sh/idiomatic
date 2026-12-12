//! The `shapes` domain concept: structural equivalence classes over a file's syntax tree.

pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
