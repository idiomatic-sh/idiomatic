//! The `syntax` concept: the kinds of Markdown trees, their numbers, names, and parent-child roles.

pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
