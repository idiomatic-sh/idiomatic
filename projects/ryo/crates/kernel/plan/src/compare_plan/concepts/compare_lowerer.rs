//! Multi-stage query substitution, extraction lowering, comparison lowering, and admission sub-concept.

mod constants;
pub mod factory;
pub mod interface;
mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
