//! The python domain's `shape_facts` concept: which expressions of a walked file are written with the same structure, read from
//! the parser's own nodes.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
