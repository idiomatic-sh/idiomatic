//! The python domain's `literal_facts` concept: what the literals of a walked file are and hold, read from the parser's own nodes.

pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

pub(crate) mod constants;
#[cfg(test)]
mod service_test;
