//! The `syntax` outbound port: CSS text in, numbered `FileTree` out.

pub(crate) mod adapters;
pub(crate) mod composition;
pub(crate) mod factory;
#[cfg(test)]
pub(crate) mod fixtures;
pub(crate) mod interface;
pub(crate) mod types;
