//! Radically simple stateless direct-pull structural matcher over `SyntaxTreeServicePort`.

pub mod concepts;
pub mod factory;
pub mod interface;
pub mod schema;
mod service;
#[cfg(test)]
mod service_test;
