//! Binary wire codec for primitive operator, table, and relation types.

pub(in crate::outbound::load) mod interface;
pub(crate) mod service;
#[cfg(test)]
mod service_test;
