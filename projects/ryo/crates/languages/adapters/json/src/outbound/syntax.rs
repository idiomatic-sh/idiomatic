//! The `syntax` outbound port: parses JSON and JSON with comments into a `FileTreeWriter`.

pub(crate) mod adapters;
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod types;

#[cfg(test)]
pub(crate) mod fixtures;
