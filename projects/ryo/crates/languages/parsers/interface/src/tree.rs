//! Compact flat preorder AST node representation, read views, checked builder, and structural validation.

mod constants;
pub mod errors;
pub mod factory;
pub mod interface;
pub mod schema;
mod service;
pub mod types;
pub mod view;

#[cfg(test)]
mod errors_test;
#[cfg(test)]
mod schema_test;
#[cfg(test)]
mod service_test;
#[cfg(test)]
mod types_test;
#[cfg(test)]
mod view_test;
