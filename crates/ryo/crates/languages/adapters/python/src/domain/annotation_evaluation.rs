//! When Python evaluates the expression of an annotation, read from a walked file's node table.
pub(crate) mod constants;
pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
