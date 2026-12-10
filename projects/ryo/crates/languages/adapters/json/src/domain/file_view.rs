//! The `file_view` domain concept: walked JSON file view, reusable scratch buffers, and element accessors.

pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
