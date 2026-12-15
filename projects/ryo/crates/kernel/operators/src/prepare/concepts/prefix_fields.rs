//! Compile and combine `tree.field_of(pos)` predicates and build per-register `NodeCheck`s.

pub mod factory;
pub mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
