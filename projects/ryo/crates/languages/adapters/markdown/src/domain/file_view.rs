//! The `file_view` concept: walked Markdown file state, reusable worker buffers, decoded token
//! store, and target path resolution.

pub(crate) mod constants;
pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
