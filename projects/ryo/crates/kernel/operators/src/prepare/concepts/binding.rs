//! Bind logical operator graphs into prepared nodes, schemas, and recipes.
pub(in crate::prepare) mod interface;
mod service;
#[cfg(test)]
mod service_test;
