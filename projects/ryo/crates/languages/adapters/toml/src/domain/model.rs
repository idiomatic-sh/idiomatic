//! The toml domain's `model` concept: how a reader is answered from the model of its file.

pub(crate) mod constants;
pub(crate) mod interface;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
