//! Iterative stack-safe `Clone`, `Drop`, and zero-copy `Borrow` lifecycle implementations for Stage-2 IR.

pub(crate) mod schema;
#[cfg(test)]
mod schema_test;
