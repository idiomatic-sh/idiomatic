//! The python domain's `language` concept: which files are Python.

pub(crate) mod constants;
pub(crate) mod factory;
mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
