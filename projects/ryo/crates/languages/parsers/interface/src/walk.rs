//! Strictly iterative O(1)-call-stack preorder traversal over compact flat preorder trees.

pub mod concepts;
mod constants;
pub mod errors;
#[cfg(test)]
mod errors_test;
pub mod factory;
pub mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
