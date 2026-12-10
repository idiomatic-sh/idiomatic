//! The `syntax` outbound port: Markdown bytes in, lossless `FileTree` out.

pub(crate) mod adapters;
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod types;

#[cfg(test)]
pub(crate) mod fixtures;
