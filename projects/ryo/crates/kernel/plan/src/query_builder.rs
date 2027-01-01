//! Typed 5-concept structural query builder lowering directly to canonical `MatchPlan` and `QueryPlan`.

/// Internal sub-concepts for the typed Query Builder.
pub mod concepts;
mod constants;
pub mod errors;
pub mod factory;
pub mod interface;
pub mod schema;
#[cfg(test)]
mod schema_test;
mod service;
#[cfg(test)]
mod service_test;
pub mod types;
