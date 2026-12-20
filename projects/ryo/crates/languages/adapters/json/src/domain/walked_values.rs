//! The `walked_values` domain concept: classifying JSON values, keys, containers, comments, and ordinals.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
