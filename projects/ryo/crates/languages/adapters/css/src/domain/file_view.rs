//! The `file_view` domain concept: walked CSS file view, reusable scratch buffers, and accessors.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
