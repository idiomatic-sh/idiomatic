//! The python domain's `terminal_facts` concept: how the body of a function of a walked file ends, read from the parser's own
//! statements.

pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
