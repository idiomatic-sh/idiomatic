//! The `nodes` domain concept: the node kinds of JSON syntax trees, named after RFC 8259.

pub(crate) mod constants;
pub(crate) mod service;
pub(crate) mod types;

#[cfg(test)]
mod service_test;
