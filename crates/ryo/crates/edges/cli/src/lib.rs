#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

#[cfg(test)]
pub(crate) mod cases;
mod edge;
mod languages;
#[cfg(test)]
mod languages_test;
mod outcome;
mod output;
pub mod resources;
