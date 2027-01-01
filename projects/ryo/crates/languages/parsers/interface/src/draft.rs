//! Reusable O(1)-stack linked draft AST arena with checked cycle prevention, bottom-up
//! span propagation, and direct preorder flattening into [`crate::tree::types::FlatTreeBuilder`].

mod constants;
pub mod factory;
pub mod interface;
mod service;
pub mod types;
pub mod view;

#[cfg(test)]
mod service_test;
#[cfg(test)]
mod types_test;
#[cfg(test)]
mod view_test;
