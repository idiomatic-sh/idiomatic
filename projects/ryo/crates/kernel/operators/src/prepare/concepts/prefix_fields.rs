//! Compile and combine `tree.field_of(pos)` predicates and build per-register `NodeCheck`s.

pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
