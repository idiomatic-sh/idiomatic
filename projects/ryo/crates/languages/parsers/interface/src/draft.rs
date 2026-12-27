//! Reusable O(1)-stack linked draft AST arena with checked cycle prevention, optional bottom-up
//! span propagation, and direct preorder flattening into [`crate::FlatTreeBuilder`].

pub mod flatten;
pub mod service;
pub mod types;

#[cfg(test)]
mod service_test;
