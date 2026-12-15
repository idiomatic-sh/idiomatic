//! The python domain's `type_facts` concept: the basic type the syntax of an expression of a walked file gives it, read from the
//! parser's own nodes.

pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;

#[cfg(test)]
mod service_test;
