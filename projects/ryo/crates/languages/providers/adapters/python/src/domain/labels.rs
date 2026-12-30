//! The python domain's `labels` concept: the vocabulary of roles a child of a tree has under its parent, the fields of `Python.asdl`.

pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
