//! The `file_view` domain concept: walked JSON file view, reusable scratch buffers, and element accessors.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
