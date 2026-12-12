//! The `model` domain concept: reusable per-file container ordinals and line-start offsets.

pub(crate) mod constants;
pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
