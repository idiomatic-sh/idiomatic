#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

#[cfg(test)]
mod cases;
pub mod factory;
pub mod locate;
pub mod tree_events;
pub mod tree_lookup;
pub mod tree_read;
pub mod tree_reports;
pub mod tree_text;
pub mod tree_write;

pub mod numbering;

pub mod trees;
