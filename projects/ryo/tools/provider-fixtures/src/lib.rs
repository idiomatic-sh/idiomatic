#![doc = include_str!("../README.md")]
pub use fixtures::{Collect, catalog, cells, collect, description, dictionaries, terms, trees};

mod fixtures;
#[cfg(test)]
mod lib_test;
