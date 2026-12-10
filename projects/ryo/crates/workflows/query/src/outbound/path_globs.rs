//! The `path_globs` plugin outbound port: validates, compiles, and evaluates repository path globs.

pub(crate) mod adapters;
pub mod constants;
pub mod errors;
pub mod factory;
pub mod interface;
pub mod schemas;
pub mod types;

#[cfg(test)]
pub(crate) mod fixtures;
