//! The go domain's `shapes` concept: what the nodes and the tokens of `go/ast` and `go/token` are in the library's tree of a file.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
