//! The typescript domain's `expression_shapes` concept: structural classes over TypeScript syntax trees.

pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
