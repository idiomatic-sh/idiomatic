//! The python domain's `key_facts` concept: which constant expressions of a walked file are equal as Python values, read from
//! the parser's own nodes.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

pub(crate) mod constants;
#[cfg(test)]
mod service_test;
