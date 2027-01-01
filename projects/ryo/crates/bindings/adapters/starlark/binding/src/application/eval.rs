//! Application service orchestrating LPT scheduling and VM batch evaluation.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;

#[cfg(test)]
mod service_test;
