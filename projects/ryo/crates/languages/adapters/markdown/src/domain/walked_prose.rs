//! The `walked_prose` concept: normalized prose run text, heading titles, and decoded code.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;

#[cfg(test)]
mod service_test;
