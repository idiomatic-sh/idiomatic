//! Iterative `Clone` and `Drop` lifecycle sub-concept for recursive query-builder types.

pub(in crate::query_builder) mod schema;
#[cfg(test)]
mod schema_test;
