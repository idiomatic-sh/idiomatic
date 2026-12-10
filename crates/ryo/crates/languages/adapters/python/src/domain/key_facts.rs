//! The python domain's `key_facts` concept: which constant expressions of a walked file are equal as Python values, read from
//! the parser's own nodes.

pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

pub(crate) mod constants;
#[cfg(test)]
mod service_test;
