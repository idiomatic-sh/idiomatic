//! The `language` domain concept: which files are JSON and which are JSON with comments.

pub(crate) mod constants;
pub(crate) mod interface;
pub(crate) mod service;

#[cfg(test)]
mod service_test;
