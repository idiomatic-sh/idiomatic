//! The rust domain's `implementations` concept: an `impl` block, declared by its header.

pub(crate) mod constants;
pub(crate) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
