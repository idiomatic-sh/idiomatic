//! Compact flat preorder AST node representation, checked builder, and structural validation.

pub mod builder;
pub mod constants;
pub mod errors;
pub mod schema;
pub mod service;
pub mod types;
pub mod validation;

#[cfg(test)]
mod types_test;
#[cfg(test)]
mod validation_test;
