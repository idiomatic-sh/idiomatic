#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]
pub use resources::query;



pub mod factory;

mod domain;
mod resources;


#[cfg(test)]
pub(crate) mod cases;
