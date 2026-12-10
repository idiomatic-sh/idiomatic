//! The `walked_documents` domain concept: one-pass document model construction over a walked TOML tree.

pub(crate) mod interface;
pub(crate) mod service;

#[cfg(test)]
mod service_test;
