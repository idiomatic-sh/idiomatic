#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub use public::rules;

#[cfg(test)]
mod cases;
/// Construct the Starlark rule-loading client.
pub mod factory;
mod internal;
mod public;
