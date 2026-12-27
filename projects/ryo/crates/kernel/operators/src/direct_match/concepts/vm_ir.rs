//! Internal compiled VM bytecode and dispatch trie IR structures for `direct_match`.

pub(crate) mod fused;
pub(crate) mod ops;
pub mod schema;
pub(crate) mod search;
pub(crate) mod trie;

#[cfg(test)]
mod schema_test;
