//! The `syntax` port: the parser library behind TOML's walk.

pub(crate) mod adapters;
pub(crate) mod composition;
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod types;

#[cfg(test)]
pub(crate) mod fixtures;
