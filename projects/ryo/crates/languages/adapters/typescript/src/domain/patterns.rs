//! The typescript domain's `patterns` concept: the regular-expression patterns a file carries, parsed by the language's library and kept
//! under the element that carries each, and what their rows read of them.

pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
