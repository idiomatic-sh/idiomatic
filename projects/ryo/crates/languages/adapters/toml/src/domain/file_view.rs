//! The `file_view` domain concept: walked TOML file view, reusable scratch buffers, and cell access.

pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
