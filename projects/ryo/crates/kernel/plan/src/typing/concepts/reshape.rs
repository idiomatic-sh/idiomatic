//! Typing for table reshaping operators: project, extend, rows, rank, words, prefixes, capture, and subtree-class.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
