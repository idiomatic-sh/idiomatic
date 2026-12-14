//! The `file_view` concept: the typescript language as the engine's walk and its fillers name it, and the view of one walked file.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
