#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub mod domain;
pub mod factory;
pub mod inbound;
pub mod outbound;

#[cfg(test)]
pub(crate) mod cases;
