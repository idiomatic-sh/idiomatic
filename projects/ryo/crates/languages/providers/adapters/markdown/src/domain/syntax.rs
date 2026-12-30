//! Markdown grammar vocabulary, file recognition, and static production closures.

pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod types;

mod service;

#[cfg(test)]
mod service_test;
