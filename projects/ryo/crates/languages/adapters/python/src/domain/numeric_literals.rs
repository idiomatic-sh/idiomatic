//! Optional numeric literal payloads read from the parser's existing scalar properties.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
