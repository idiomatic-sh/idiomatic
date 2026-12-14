//! The go domain's `statements` concept: the nodes of `go/ast` a switch, a select, a loop, a receive, a label and a branch are made
//! of, which the library's tree does not group the way `go/ast` does.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;

#[cfg(test)]
mod service_test;
