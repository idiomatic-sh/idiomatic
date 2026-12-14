//! The `syntax` domain concept: JSON tree kinds, fields, dialects, and vocabulary conversions.

pub(crate) mod constants;
pub(crate) mod factory;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
