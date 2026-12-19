//! The `file_view` domain concept: walked HTML file view, reusable scratch buffers, and tree reads.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
