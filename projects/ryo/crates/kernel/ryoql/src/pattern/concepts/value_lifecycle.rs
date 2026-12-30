//! Private sub-concept for iterative `Clone` and `Drop` of recursive value and predicate trees.
pub(in crate::pattern) mod schema;
#[cfg(test)]
mod schema_test;
