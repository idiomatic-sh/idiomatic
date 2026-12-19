//! The python domain's `spec_facts` concept: where the format specifications of the f-strings of a walked file stand, read from
//! the node table.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;

pub(crate) mod constants;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
