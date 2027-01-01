#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

mod application;
#[cfg(test)]
pub(crate) mod cases;
mod domain;
/// Composition root constructing the Starlark query-script binding workflow.
pub mod factory;
/// Inbound use cases for loading Starlark query scripts.
pub mod inbound;
mod outbound;
