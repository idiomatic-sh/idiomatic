//! Deterministic length-prefixed hashing for rules, host relations, observations, and project
//! context inputs feeding scope and admission keys.

pub mod factory;
pub mod interface;
mod service;
pub mod types;

#[cfg(test)]
mod service_test;
