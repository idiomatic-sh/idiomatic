//! Radically simple stateless direct-pull structural matcher over `SyntaxTreeServicePort`.

pub mod concepts;
pub mod errors;
pub(crate) mod factory;
pub mod interface;
pub mod schema;
mod service;

#[cfg(test)]
mod schema_test;
#[cfg(test)]
mod service_test;
