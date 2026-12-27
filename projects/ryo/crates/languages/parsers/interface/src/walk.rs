//! Strictly iterative O(1)-call-stack preorder traversal over flat preorder trees.

pub mod errors;
pub mod interface;
pub mod service;
pub mod types;

#[cfg(test)]
mod service_test;
