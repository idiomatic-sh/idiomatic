//! The python domain's `expression_fields` concept: the field each child of an expression fills, read from the typed node.

pub(crate) mod factory;
pub(crate) mod interface;
pub(crate) mod service;

#[cfg(test)]
mod service_test;
