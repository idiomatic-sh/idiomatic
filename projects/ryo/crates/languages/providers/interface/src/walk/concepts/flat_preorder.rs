//! Shared zero-overhead preorder traversal over flat preorder AST node slices.

pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
