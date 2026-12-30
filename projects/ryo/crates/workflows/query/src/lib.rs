#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

mod application;
#[cfg(test)]
pub(crate) mod cases;
mod domain;
/// Construct the query workflow with caller-selected ports.
pub mod factory;
/// Inbound query execution use cases.
pub mod inbound;
mod outbound;
