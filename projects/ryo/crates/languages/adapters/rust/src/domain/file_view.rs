//! The `file_view` domain concept: walked file view, scratch buffers, and row-filling macros.

pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
