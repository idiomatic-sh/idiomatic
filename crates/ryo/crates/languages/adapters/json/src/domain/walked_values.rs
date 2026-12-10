//! The `walked_values` domain concept: classifying JSON values, keys, containers, comments, and ordinals.

pub(crate) mod interface;
pub(crate) mod service;

#[cfg(test)]
mod service_test;
