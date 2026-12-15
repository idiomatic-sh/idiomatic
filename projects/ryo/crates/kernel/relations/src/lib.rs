#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

#[cfg(test)]
mod cases;
#[macro_use]
pub mod catalog;
pub mod cells;
pub mod description;
pub mod factory;
pub mod form;
pub mod row_writer;
pub mod rows;
pub mod terms;
