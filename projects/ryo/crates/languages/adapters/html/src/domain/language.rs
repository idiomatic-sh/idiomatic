//! The `language` domain concept: which files are HTML and the provider's identity.

pub(crate) mod constants;
pub(crate) mod interface;
pub(crate) mod service;

#[cfg(test)]
mod service_test;
