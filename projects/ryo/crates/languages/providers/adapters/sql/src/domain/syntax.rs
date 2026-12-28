//! SQL syntax vocabulary, kind encoding, and file extension recognition.

pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
