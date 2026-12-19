//! The python domain's `node_fields` concept: the field each child of a node fills, read from the typed node.

pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;

#[cfg(test)]
mod service_test;
