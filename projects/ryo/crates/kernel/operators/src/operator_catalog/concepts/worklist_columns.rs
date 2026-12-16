//! Bind the worklist source and transition fields to the chosen readers.
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod schema;
mod service;
#[cfg(test)]
mod service_test;
