#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub use resources::query;

/// Construct SDK entries and register caller-selected language providers.
pub mod factory;
mod resources;

#[cfg(test)]
pub(crate) mod cases;
