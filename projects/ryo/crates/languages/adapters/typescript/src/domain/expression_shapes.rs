//! The typescript domain's `expression_shapes` concept: structural classes over TypeScript syntax trees.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
