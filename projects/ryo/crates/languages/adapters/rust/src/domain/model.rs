//! The `model` domain concept: reusable per-file analysis indexes.

pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
