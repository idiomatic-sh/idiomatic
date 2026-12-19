//! Binary wire codec for primitive operator, table, and relation types.

pub(crate) mod factory;
pub(crate) mod interface;
mod service;
#[cfg(test)]
mod service_test;
