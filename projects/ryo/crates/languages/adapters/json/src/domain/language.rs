//! The `language` domain concept: which files are JSON and which are JSON with comments.

pub(crate) mod constants;
pub(crate) mod factory;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
