//! The toml domain's `key_slots` concept: how the pass knows a key of a document again.

pub(crate) mod constants;
pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
