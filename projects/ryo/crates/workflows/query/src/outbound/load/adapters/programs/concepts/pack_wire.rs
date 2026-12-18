//! Compact fail-closed binary wire reader/writer for `.ryopack` payload serialization.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
pub(crate) mod types;
