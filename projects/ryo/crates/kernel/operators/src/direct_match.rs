//! Radically simple direct-pull structural matcher over `SyntaxTreeServicePort`.

pub mod concepts;
pub mod errors;
pub(crate) mod factory;
pub mod interface;
pub mod schema;
mod service;
pub mod types;

#[cfg(test)]
mod schema_test;
#[cfg(test)]
mod service_test;
