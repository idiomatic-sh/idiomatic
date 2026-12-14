//! The `model` concept: the sections a file's headings open, which nest as the headings' levels do.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
