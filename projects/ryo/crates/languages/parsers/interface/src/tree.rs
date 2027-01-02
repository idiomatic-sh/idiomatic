//! Flat preorder AST types, validated index/offset schemas, errors, and test-only validators.

pub mod errors;
#[cfg(test)]
mod errors_test;
pub mod schema;
#[cfg(test)]
mod schema_test;
pub mod types;
#[cfg(any(test, feature = "testing"))]
pub mod types_test;
