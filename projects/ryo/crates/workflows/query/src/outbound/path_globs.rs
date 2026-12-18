//! The `path_globs` plugin outbound port: validates, compiles, and evaluates repository path globs.

pub(crate) mod adapters;
pub(crate) mod constants;
pub(crate) mod errors;
pub(crate) mod interface;
mod schemas;
pub(crate) mod types;

#[cfg(test)]
pub(crate) mod fixtures;
