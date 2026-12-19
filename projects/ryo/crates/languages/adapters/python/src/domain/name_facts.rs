//! The python domain's `name_facts` concept: the names the nodes of a walked file write, read from the parser's own nodes.

pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
