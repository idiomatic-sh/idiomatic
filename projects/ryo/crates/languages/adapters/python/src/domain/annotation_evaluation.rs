//! When Python evaluates the expression of an annotation, read from a walked file's node table.
pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
