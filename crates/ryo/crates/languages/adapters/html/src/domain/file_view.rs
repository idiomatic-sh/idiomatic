//! The `file_view` domain concept: walked HTML file view, reusable scratch buffers, and tree reads.

pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
