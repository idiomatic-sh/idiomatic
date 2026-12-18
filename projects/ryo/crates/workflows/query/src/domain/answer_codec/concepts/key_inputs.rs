//! Deterministic length-prefixed hashing for rules, host relations, observations, and project
//! context inputs feeding scope and admission keys.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
